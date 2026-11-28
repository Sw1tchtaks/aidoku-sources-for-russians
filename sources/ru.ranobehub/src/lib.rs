#![no_std]
extern crate alloc;

mod models;

use aidoku::helpers::uri::encode_uri_component;
use aidoku::imports::html::Html;
use aidoku::imports::net::{Request, TimeUnit, set_rate_limit};
use aidoku::prelude::*;
use aidoku::{
	Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, FilterValue, Home, HomeComponent,
	HomeComponentValue, HomeLayout, ImageRequestProvider, Link, Listing, ListingKind,
	ListingProvider, Manga, MangaPageResult, MangaStatus, Page, PageContent, PageContext, Result,
	Source, Viewer,
	alloc::{String, Vec},
};
use alloc::format;
use alloc::string::ToString;
use serde::de::DeserializeOwned;

use models::{
	CatalogEnvelope, ChapterContentEnvelope, ChaptersEnvelope, SITE_URL, SearchEnvelope,
	absolutize, extract_image_urls, parse_status, strip_html,
};

const API_URL: &str = "https://ranobehub.org/api";
const CHAPTERS_PAGE_LIMIT: i32 = 200;
const MAX_CHAPTER_PAGES: i32 = 25;
const USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";

fn fetch_bytes(url: &str, accept: &str) -> Result<Vec<u8>> {
	let response = Request::get(url)?
		.header("User-Agent", USER_AGENT)
		.header("Referer", SITE_URL)
		.header("Accept", accept)
		.header("Accept-Language", "ru,en;q=0.9")
		.send()?;
	let status = response.status_code();
	let bytes = response.get_data()?;
	if !(200..300).contains(&status) {
		let preview = preview(&bytes);
		println!("[ranobehub] HTTP {status} for {url}: {preview}");
		return Err(error!("RanobeHub HTTP {status}"));
	}
	Ok(bytes)
}

fn fetch_json<T: DeserializeOwned>(url: &str) -> Result<T> {
	let bytes = fetch_bytes(url, "application/json")?;
	serde_json::from_slice(&bytes).map_err(|e| {
		let preview = preview(&bytes);
		error!("RanobeHub decode {url}: {e}; body: {preview}")
	})
}

fn fetch_catalog(sort: &str, page: i32) -> Result<MangaPageResult> {
	let page = page.max(1);
	let url = format!("{API_URL}/catalog?page={page}&sort={sort}");
	let envelope: CatalogEnvelope = fetch_json(&url)?;
	let entries: Vec<Manga> = envelope.items.into_iter().map(|i| i.into_manga()).collect();
	let has_next_page = envelope.page < envelope.pages && !entries.is_empty();
	Ok(MangaPageResult {
		entries,
		has_next_page,
	})
}

fn preview(bytes: &[u8]) -> String {
	let n = bytes.len().min(300);
	String::from_utf8_lossy(&bytes[..n]).into_owned()
}

struct RanobeHub;

impl Source for RanobeHub {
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
		let trimmed = query
			.as_ref()
			.map(|q| q.trim().to_string())
			.filter(|q| !q.is_empty());
		if let Some(q) = trimmed {
			if page != 1 {
				return Ok(MangaPageResult::default());
			}
			let url = format!(
				"{API_URL}/search?q={}",
				encode_uri_component(q.as_str())
			);
			let envelope: SearchEnvelope = fetch_json(&url)?;
			let entries: Vec<Manga> = envelope.books.into_iter().map(|b| b.into_manga()).collect();
			Ok(MangaPageResult {
				entries,
				has_next_page: false,
			})
		} else {
			fetch_catalog("popular", page)
		}
	}

	fn get_manga_update(
		&self,
		manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let id = manga.key.clone();
		let mut updated = manga;
		updated.viewer = Viewer::Vertical;
		updated.content_rating = ContentRating::Safe;
		if updated.url.is_none() {
			updated.url = Some(format!("{SITE_URL}/ranobe/{id}"));
		}

		if needs_details
			&& (updated.title.is_empty()
				|| updated.title == id
				|| updated.cover.is_none()
				|| updated.description.is_none())
		{
			let page_url = format!("{SITE_URL}/ranobe/{id}");
			if let Ok(bytes) = fetch_bytes(&page_url, "text/html,application/xhtml+xml,*/*;q=0.8") {
				if let Ok(doc) = Html::parse_with_url(bytes, SITE_URL) {
					if let Some(canonical) = doc
						.select_first("link[rel=\"canonical\"]")
						.and_then(|e| e.attr("href"))
						.filter(|s| !s.trim().is_empty())
					{
						updated.url = Some(absolutize(&canonical));
					}
					if updated.title.is_empty() || updated.title == id {
						if let Some(t) = doc
							.select_first("h1")
							.and_then(|e| e.text())
							.or_else(|| {
								doc.select_first("meta[property=\"og:title\"]")
									.and_then(|e| e.attr("content"))
							})
							.map(|s| s.trim().to_string())
							.filter(|s| !s.is_empty())
						{
							updated.title = t;
						}
					}
					if updated.description.is_none() {
						updated.description = doc
							.select_first("meta[property=\"og:description\"]")
							.or_else(|| doc.select_first("meta[name=\"description\"]"))
							.and_then(|e| e.attr("content"))
							.map(|s| s.trim().to_string())
							.filter(|s| !s.is_empty());
					}
					if updated.cover.is_none() {
						updated.cover = doc
							.select_first("img[src*=\"/api/media/\"], img[src*=\"/api/posters/\"]")
							.and_then(|e| e.attr("src"))
							.map(|s| absolutize(&s));
					}
					if updated.status == MangaStatus::Unknown {
						if let Some(status_text) = doc
							.select_first("a[href*=\"/ranobe?status=\"]")
							.and_then(|e| e.text())
						{
							updated.status = parse_status(Some(&status_text));
						}
					}
				}
			}
		}

		if needs_chapters {
			let book_url = updated
				.url
				.clone()
				.unwrap_or_else(|| format!("{SITE_URL}/ranobe/{id}"));
			let mut chapters: Vec<Chapter> = Vec::new();
			let mut offset = 0i32;
			for _ in 0..MAX_CHAPTER_PAGES {
				let url = format!(
					"{API_URL}/books/{id}/chapters?offset={offset}&limit={CHAPTERS_PAGE_LIMIT}&sort=desc"
				);
				let envelope: ChaptersEnvelope = fetch_json(&url)?;
				let count = envelope.items.len();
				chapters.extend(
					envelope
						.items
						.into_iter()
						.map(|c| c.into_chapter(&book_url)),
				);
				match envelope.next_offset {
					Some(next) if count > 0 && next > offset => offset = next,
					_ => break,
				}
			}
			updated.chapters = Some(chapters);
		}

		Ok(updated)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let url = format!("{API_URL}/chapters/{}", chapter.key);
		let envelope: ChapterContentEnvelope = fetch_json(&url)?;
		let raw = envelope
			.chapter
			.and_then(|c| c.html.or(c.text))
			.unwrap_or_default();

		let mut pages: Vec<Page> = extract_image_urls(&raw)
			.into_iter()
			.map(|u| Page {
				content: PageContent::url(u),
				..Default::default()
			})
			.collect();

		let text = strip_html(&raw);
		if !text.is_empty() {
			pages.push(Page {
				content: PageContent::text(text),
				..Default::default()
			});
		}

		if pages.is_empty() {
			println!("[ranobehub] empty chapter content for {}", chapter.key);
			pages.push(Page {
				content: PageContent::text(String::new()),
				..Default::default()
			});
		}
		Ok(pages)
	}
}

impl ListingProvider for RanobeHub {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let sort = match listing.id.as_str() {
			"updated" => "updated",
			"rating" => "rating",
			"new" => "new",
			_ => "popular",
		};
		fetch_catalog(sort, page)
	}
}

impl Home for RanobeHub {
	fn get_home(&self) -> Result<HomeLayout> {
		let popular = fetch_catalog("popular", 1)?.entries;
		let updated = fetch_catalog("updated", 1)
			.map(|r| r.entries)
			.unwrap_or_default();
		let rating = fetch_catalog("rating", 1)
			.map(|r| r.entries)
			.unwrap_or_default();
		let newest = fetch_catalog("new", 1)
			.map(|r| r.entries)
			.unwrap_or_default();

		let big_entries: Vec<Manga> = popular.iter().take(3).cloned().collect();
		let more_popular: Vec<Manga> = popular.into_iter().skip(3).collect();

		let mut components = Vec::with_capacity(5);
		if !big_entries.is_empty() {
			components.push(HomeComponent {
				title: Some("Популярное".to_string()),
				subtitle: Some("Читают сейчас".to_string()),
				value: HomeComponentValue::BigScroller {
					entries: big_entries,
					auto_scroll_interval: Some(8.0),
				},
			});
		}
		push_scroller(
			&mut components,
			"popular",
			"Ещё популярное",
			"Продолжение подборки",
			more_popular,
		);
		push_scroller(
			&mut components,
			"updated",
			"Последние обновления",
			"Свежие главы",
			updated,
		);
		push_scroller(
			&mut components,
			"rating",
			"Высокий рейтинг",
			"Лучшее по оценкам",
			rating,
		);
		push_scroller(
			&mut components,
			"new",
			"Новинки",
			"Новые тайтлы",
			newest,
		);

		Ok(HomeLayout { components })
	}
}

fn push_scroller(
	components: &mut Vec<HomeComponent>,
	id: &'static str,
	title: &'static str,
	subtitle: &'static str,
	entries: Vec<Manga>,
) {
	if entries.is_empty() {
		return;
	}
	components.push(HomeComponent {
		title: Some(title.to_string()),
		subtitle: Some(subtitle.to_string()),
		value: HomeComponentValue::Scroller {
			entries: entries.into_iter().map(Link::from).collect(),
			listing: Some(Listing {
				id: id.to_string(),
				name: title.to_string(),
				kind: ListingKind::Default,
			}),
		},
	});
}

impl ImageRequestProvider for RanobeHub {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?
			.header("User-Agent", USER_AGENT)
			.header("Referer", SITE_URL))
	}
}

impl DeepLinkHandler for RanobeHub {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		// /ranobe/{id}-...  or  /ranobe/{id}/{vol}/{chap}
		let Some(after) = url.split("/ranobe/").nth(1) else {
			return Ok(None);
		};
		let mut parts = after.split('/');
		let first = parts.next().unwrap_or("");
		// Numeric prefix may be followed by "-slug-text"; cut it.
		let id_str = first
			.split(|c: char| c == '-' || c == '?')
			.next()
			.unwrap_or("");
		if id_str.is_empty() || !id_str.chars().all(|c| c.is_ascii_digit()) {
			return Ok(None);
		}
		Ok(Some(DeepLinkResult::Manga {
			key: id_str.to_string(),
		}))
	}
}

register_source!(
	RanobeHub,
	ListingProvider,
	Home,
	ImageRequestProvider,
	DeepLinkHandler
);
