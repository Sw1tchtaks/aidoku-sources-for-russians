#![no_std]
extern crate alloc;

mod parser;

use aidoku::helpers::uri::encode_uri_component;
use aidoku::imports::defaults::{DefaultValue, defaults_get, defaults_set};
use aidoku::imports::html::{Document, Html};
use aidoku::imports::net::{Request, TimeUnit, set_rate_limit};
use aidoku::prelude::*;
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, HashMap, Home, HomeComponent,
	HomeComponentValue, HomeLayout, ImageRequestProvider, Link, Listing, ListingKind,
	ListingProvider, Manga, MangaPageResult, Page, PageContent, PageContext, Result, Source,
	WebLoginHandler,
	alloc::{String, Vec},
};
use alloc::format;
use alloc::string::ToString;

const DEFAULT_BASE_URL: &str = "https://ranobes.com";
const STORED_COOKIE_KEY: &str = "ranobes.cookie";
const PAGE_SIZE: i32 = 10;
// Each chapter list page = 1 HTTP request. Capped to 10 (≈250 chapters)
// because previously walking 50 pages triggered DDoS-Guard 403s.
const CHAPTER_LIST_PAGES_CAP: i32 = 10;

fn base_url() -> String {
	let mut url = defaults_get::<String>("baseUrl").unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
	while url.ends_with('/') {
		url.pop();
	}
	url
}

fn stored_cookie() -> Option<String> {
	defaults_get::<String>(STORED_COOKIE_KEY).filter(|s| !s.trim().is_empty())
}

fn manual_cookies() -> Option<String> {
	defaults_get::<String>("manualCookies").filter(|s| !s.trim().is_empty())
}

fn attach_cookies(mut req: Request) -> Request {
	match (manual_cookies(), stored_cookie()) {
		(Some(m), Some(c)) => req = req.header("Cookie", &format!("{m}; {c}")),
		(Some(m), None) => req = req.header("Cookie", &m),
		(None, Some(c)) => req = req.header("Cookie", &c),
		(None, None) => {}
	}
	req
}

fn is_browser_check_html(bytes: &[u8]) -> bool {
	let n = bytes.len().min(2048);
	let preview = String::from_utf8_lossy(&bytes[..n]);
	preview.contains("vb_gate")
		|| preview.contains("Проверяем браузер")
		|| preview.contains("Одну минуту")
		|| preview.contains("Just a moment")
		|| preview.contains("DDoS-Guard")
		|| preview.contains("cf-browser-verification")
}

fn fetch_html(url: &str) -> Result<Document> {
	let base = base_url();
	// Omit User-Agent so Aidoku injects WKWebView's real UA consistently with WebView cookies.
	let req = Request::get(url)?
		.header("Referer", &format!("{base}/"))
		.header(
			"Accept",
			"text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
		)
		.header("Accept-Language", "ru,en;q=0.9")
		.header("Sec-Fetch-Dest", "document")
		.header("Sec-Fetch-Mode", "navigate")
		.header("Sec-Fetch-Site", "same-origin")
		.header("Upgrade-Insecure-Requests", "1");
	let response = attach_cookies(req).send()?;
	let status = response.status_code();
	let bytes = response.get_data()?;
	if matches!(status, 403 | 429 | 503) || is_browser_check_html(&bytes) {
		return Err(error!(
			"Ranobes требует проверку браузера (HTTP {status}). Откройте Настройки → Ranobes → «Пройти проверку в WebView» и дождитесь загрузки каталога, либо вставьте Cookies из браузера."
		));
	}
	if !(200..300).contains(&status) {
		return Err(error!("Ranobes HTTP {} for {}", status, url));
	}
	Html::parse_with_url(bytes, &base).map_err(|e| error!("Ranobes parse error: {:?}", e))
}

fn catalog_url(base: &str, page: i32) -> String {
	if page <= 1 {
		format!("{base}/ranobe/")
	} else {
		format!("{base}/ranobe/page/{page}/")
	}
}

fn parse_listing(doc: &Document) -> MangaPageResult {
	// Tile element is `<article class="block story shortstory ...">`. Use the
	// tag-agnostic class selector so we also handle any future <div>-based theme.
	let mut entries = parse_listing_with_selector(doc, ".block.story.shortstory");
	if entries.is_empty() {
		entries = parse_listing_with_selector(doc, ".shortstory");
	}
	if entries.is_empty() {
		entries = parse_listing_with_selector(doc, "article");
	}
	let has_next_page = doc.select_first(".page_next a, a.page_next").is_some();
	MangaPageResult {
		entries,
		has_next_page,
	}
}

fn parse_listing_with_selector(doc: &Document, selector: &str) -> Vec<Manga> {
	doc.select(selector)
		.map(|list| {
			list.into_iter()
				.filter_map(|el| parser::parse_tile(&el))
				.collect::<Vec<_>>()
		})
		.unwrap_or_default()
}

struct Ranobes;

impl Source for Ranobes {
	fn new() -> Self {
		set_rate_limit(2, 1, TimeUnit::Seconds);
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		_filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let base = base_url();
		let url = if let Some(q) = query.as_ref().filter(|q| !q.trim().is_empty()) {
			let from = (PAGE_SIZE * (page - 1).max(0)).max(0);
			format!(
				"{base}/index.php?do=search&subaction=search&search_start={from}&full_search=0&result_from={from}&story={}",
				encode_uri_component(q.as_str())
			)
		} else {
			catalog_url(&base, page)
		};
		let doc = fetch_html(&url)?;
		Ok(parse_listing(&doc))
	}

	fn get_manga_update(
		&self,
		manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let key = manga.key.clone();
		let base = base_url();
		let mut updated = manga;

		if needs_details || needs_chapters {
			let details_url = parser::manga_url(&base, &key);
			let doc = fetch_html(&details_url)?;

			if needs_details {
				updated.url = Some(details_url);
				parser::fill_details(&doc, &mut updated);
			}

			if needs_chapters {
				let first_chapter_href = doc
					.select_first(".chapters-scroll-list a")
					.and_then(|el| el.attr("abs:href").or_else(|| el.attr("href")))
					.or_else(|| {
						doc.select_first("a[href*='/chapters/']")
							.and_then(|el| el.attr("abs:href").or_else(|| el.attr("href")))
					});
				let chapter_slug = first_chapter_href
					.as_deref()
					.and_then(parser::chapter_slug_from_link)
					.map(|s| s.to_string());
				let mut chapters: Vec<Chapter> = Vec::new();
				if let Some(slug) = chapter_slug {
					for page_num in 1..=CHAPTER_LIST_PAGES_CAP {
						let url = format!("{base}/chapters/{slug}/page/{page_num}/");
						let page_doc = fetch_html(&url)?;
						let rows = page_doc
							.select("div.cat_block.cat_line")
							.map(|list| {
								list.into_iter()
									.filter_map(|el| parser::parse_chapter_row(&el))
									.collect::<Vec<_>>()
							})
							.unwrap_or_default();
						if rows.is_empty() {
							break;
						}
						let exhausted = page_doc.select_first(".page_next a, a.page_next").is_none();
						chapters.extend(rows);
						if exhausted {
							break;
						}
					}
				}
				updated.chapters = Some(chapters);
			}
		}

		Ok(updated)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let base = base_url();
		let url = parser::chapter_url(&base, &chapter.key);
		let doc = fetch_html(&url)?;
		let pieces = parser::extract_chapter_pieces(&doc);
		if pieces.is_empty() {
			println!("[ranobes] empty body for {url}");
		}
		let pages: Vec<Page> = pieces
			.into_iter()
			.map(|p| match p {
				parser::ChapterPiece::Image(u) => Page {
					content: PageContent::url(u),
					..Default::default()
				},
				parser::ChapterPiece::Text(t) => Page {
					content: PageContent::text(t),
					..Default::default()
				},
			})
			.collect();
		Ok(pages)
	}
}

impl ListingProvider for Ranobes {
	fn get_manga_list(&self, _listing: Listing, page: i32) -> Result<MangaPageResult> {
		let base = base_url();
		let url = catalog_url(&base, page);
		let doc = fetch_html(&url)?;
		Ok(parse_listing(&doc))
	}
}

impl Home for Ranobes {
	fn get_home(&self) -> Result<HomeLayout> {
		let base = base_url();
		let url = catalog_url(&base, 1);
		let doc = fetch_html(&url)?;
		let entries = parse_listing(&doc).entries;
		let big_entries: Vec<Manga> = entries.iter().take(5).cloned().collect();
		let scroller_entries: Vec<Link> = entries.into_iter().skip(5).map(Link::from).collect();
		let components = alloc::vec![
			HomeComponent {
				title: Some("Популярное".to_string()),
				subtitle: None,
				value: HomeComponentValue::BigScroller {
					entries: big_entries,
					auto_scroll_interval: Some(8.0),
				},
			},
			HomeComponent {
				title: Some("Каталог".to_string()),
				subtitle: None,
				value: HomeComponentValue::Scroller {
					entries: scroller_entries,
					listing: Some(Listing {
						id: "popular".to_string(),
						name: "Каталог".to_string(),
						kind: ListingKind::Default,
					}),
				},
			},
		];
		Ok(HomeLayout { components })
	}
}

impl ImageRequestProvider for Ranobes {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		let base = base_url();
		let req = Request::get(url)?
			.header(
				"Accept",
				"image/avif,image/webp,image/apng,image/*,*/*;q=0.8",
			)
			.header("Referer", &format!("{base}/"))
			.header("Sec-Fetch-Dest", "image")
			.header("Sec-Fetch-Mode", "no-cors");
		Ok(attach_cookies(req))
	}
}

impl WebLoginHandler for Ranobes {
	fn handle_web_login(&self, _key: String, cookies: HashMap<String, String>) -> Result<bool> {
		if cookies.is_empty() {
			return Ok(false);
		}
		let has_clearance_or_auth = cookies.iter().any(|(name, _)| {
			let lower = name.to_lowercase();
			lower.contains("cf_clearance")
				|| lower.contains("ddg")
				|| lower.contains("vb")
				|| lower.contains("dle_user")
				|| lower.contains("auth")
				|| lower.contains("token")
		});
		if !has_clearance_or_auth && cookies.len() < 2 {
			println!(
				"[ranobes] login: {} cookies, waiting for browser verification cookie",
				cookies.len()
			);
			return Ok(false);
		}

		let mut header = String::new();
		for (k, v) in cookies.iter() {
			if !header.is_empty() {
				header.push_str("; ");
			}
			header.push_str(k);
			header.push('=');
			header.push_str(v);
		}
		defaults_set(STORED_COOKIE_KEY, DefaultValue::String(header));
		println!("[ranobes] login: stored {} cookies", cookies.len());
		Ok(true)
	}
}

impl DeepLinkHandler for Ranobes {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		if let Some(key) = parser::url_to_manga_key(&url) {
			return Ok(Some(DeepLinkResult::Manga { key }));
		}
		if let Some(key) = parser::url_to_chapter_key(&url) {
			// We don't know the manga slug from a chapter URL alone — leave manga_key
			// blank; Aidoku will fall back to looking it up.
			return Ok(Some(DeepLinkResult::Chapter {
				manga_key: String::new(),
				key,
			}));
		}
		Ok(None)
	}
}

register_source!(
	Ranobes,
	ListingProvider,
	Home,
	ImageRequestProvider,
	WebLoginHandler,
	DeepLinkHandler
);
