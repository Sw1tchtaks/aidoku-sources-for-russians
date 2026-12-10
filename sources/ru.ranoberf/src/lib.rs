#![no_std]
extern crate alloc;

mod models;

use aidoku::imports::defaults::defaults_get;
use aidoku::imports::html::{Document, Html};
use aidoku::imports::net::{Request, Response, TimeUnit, set_rate_limit};
use aidoku::prelude::*;
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Home, HomeComponent, HomeComponentValue,
	HomeLayout, ImageRequestProvider, Link, Listing, ListingKind, ListingProvider, Manga,
	MangaPageResult, Page, PageContent, PageContext, Result, Source,
	alloc::{String, Vec},
};
use alloc::format;
use alloc::string::ToString;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use models::{
	BookFull, CatalogEnvelope, ChapterPageProps, DEFAULT_SITE_URL, FALLBACK_SITE_URL,
	HomePageProps, NextData, merge_book_into, strip_html,
};

const PAGE_SIZE: usize = 24;

fn base_url() -> String {
	let mut url = defaults_get::<String>("baseUrl")
		.filter(|s| !s.trim().is_empty())
		.unwrap_or_else(|| DEFAULT_SITE_URL.to_string());
	while url.ends_with('/') {
		url.pop();
	}
	url
}

fn fallback_base_url(current: &str) -> &'static str {
	if current == DEFAULT_SITE_URL {
		FALLBACK_SITE_URL
	} else {
		DEFAULT_SITE_URL
	}
}

fn build_request(url: &str, referer: &str, accept: &str) -> Result<Request> {
	Ok(Request::get(url)?
		.header("Referer", referer)
		.header("Accept", accept)
		.header("Accept-Language", "ru,en;q=0.9"))
}

fn send_once(url: &str, referer: &str, accept: &str) -> Result<Vec<u8>> {
	let mut last_err = None;
	for attempt in 1..=2 {
		match build_request(url, referer, accept)?.send() {
			Ok(response) => return read_response(response, url),
			Err(e) => {
				println!("[ranoberf] request attempt {attempt} failed for {url}: {e:?}");
				last_err = Some(e);
			}
		}
	}
	Err(error!(
		"Ранобэ.рф: ошибка сети ({:?})",
		last_err.expect("at least one attempt")
	))
}

fn read_response(response: Response, url: &str) -> Result<Vec<u8>> {
	let status = response.status_code();
	let bytes = response.get_data()?;
	if !(200..300).contains(&status) {
		let preview = preview(&bytes);
		println!("[ranoberf] HTTP {status} for {url}: {preview}");
		return Err(error!("Ранобэ.рф HTTP {status}"));
	}
	Ok(bytes)
}

fn fetch_path(path: &str, accept: &str) -> Result<(String, Vec<u8>)> {
	let normalized = if path.starts_with('/') {
		path.to_string()
	} else {
		format!("/{path}")
	};
	let primary = base_url();
	let primary_url = format!("{primary}{normalized}");
	match send_once(&primary_url, &primary, accept) {
		Ok(bytes) => Ok((primary, bytes)),
		Err(primary_err) => {
			let secondary = fallback_base_url(&primary).to_string();
			let secondary_url = format!("{secondary}{normalized}");
			println!(
				"[ranoberf] {primary_url} failed ({primary_err:?}), retrying via {secondary_url}"
			);
			let bytes = send_once(&secondary_url, &secondary, accept)?;
			Ok((secondary, bytes))
		}
	}
}

fn fetch_json_path<T: DeserializeOwned>(path: &str) -> Result<(String, T)> {
	let (used_base, bytes) = fetch_path(path, "application/json,text/plain,*/*")?;
	let parsed = serde_json::from_slice(&bytes).map_err(|e| {
		let preview = preview(&bytes);
		error!("Ранобэ.рф decode {path}: {e}; body: {preview}")
	})?;
	Ok((used_base, parsed))
}

fn fetch_html_path(path: &str) -> Result<(String, Document)> {
	let (used_base, bytes) = fetch_path(
		path,
		"text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
	)?;
	let doc = Html::parse_with_url(bytes, &used_base)
		.map_err(|e| error!("Ранобэ.рф parse: {:?}", e))?;
	Ok((used_base, doc))
}

fn books_page_path(order: &str, page: i32) -> String {
	format!(
		"/v3/books?page={}&pageSize={PAGE_SIZE}&expand=verticalImage&order={order}",
		page.max(1)
	)
}

fn envelope_to_page_result(
	envelope: CatalogEnvelope,
	used_base: &str,
	fallback_page_size: usize,
) -> MangaPageResult {
	let has_next_page = match envelope.pages_data.as_ref() {
		Some(pd) => match (pd.current_page, pd.page_count) {
			(Some(cur), Some(total)) => cur < total,
			_ => envelope.items.len() >= fallback_page_size,
		},
		None => envelope.items.len() >= fallback_page_size,
	};
	let entries = envelope
		.items
		.into_iter()
		.map(|item| item.into_manga(used_base))
		.collect();
	MangaPageResult {
		entries,
		has_next_page,
	}
}

fn fetch_books_page(order: &str, page: i32) -> Result<MangaPageResult> {
	let page = page.max(1);
	let api_path = books_page_path(order, page);
	match fetch_json_path::<CatalogEnvelope>(&api_path) {
		Ok((used_base, envelope)) => Ok(envelope_to_page_result(envelope, &used_base, PAGE_SIZE)),
		Err(e) => {
			println!("[ranoberf] {api_path} failed, falling back to homepage: {e:?}");
			let home_path = if page <= 1 {
				"/".to_string()
			} else {
				format!("/?page={page}")
			};
			let (used_base, doc) = fetch_html_path(&home_path)?;
			let props: HomePageProps = extract_next_props(&doc)?;
			let envelope = props
				.total_data
				.ok_or_else(|| error!("Ранобэ.рф: totalData missing in home page props"))?;
			Ok(envelope_to_page_result(envelope, &used_base, 16))
		}
	}
}

fn fetch_all_books_for_search() -> Result<(String, CatalogEnvelope)> {
	fetch_json_path::<CatalogEnvelope>("/v3/books?expand=verticalImage&order=popular")
		.or_else(|_| fetch_json_path::<CatalogEnvelope>("/v3/book"))
}

/// Extract the JSON payload from a Next.js `<script id="__NEXT_DATA__">` tag
/// and deserialize it into the requested page-props shape.
fn extract_next_props<T: DeserializeOwned>(doc: &Document) -> Result<T> {
	let script = doc
		.select_first("script#__NEXT_DATA__")
		.ok_or(error!("Ранобэ.рф: __NEXT_DATA__ script not found"))?;
	let json = script
		.data()
		.or_else(|| script.html())
		.ok_or(error!("Ранобэ.рф: __NEXT_DATA__ script has no contents"))?;
	let next: NextData<T> = serde_json::from_str(&json)
		.map_err(|e| error!("Ранобэ.рф: __NEXT_DATA__ decode: {e}"))?;
	Ok(next.props.page_props)
}

fn preview(bytes: &[u8]) -> String {
	let n = bytes.len().min(300);
	String::from_utf8_lossy(&bytes[..n]).into_owned()
}

fn url_to_path(url: &str) -> String {
	if let Some(after_proto) = url.split_once("://") {
		match after_proto.1.split_once('/') {
			Some((_, rest)) => format!("/{rest}"),
			None => "/".to_string(),
		}
	} else if url.starts_with('/') {
		url.to_string()
	} else {
		format!("/{url}")
	}
}

#[derive(Deserialize)]
struct BookPagePropsRaw {
	book: Option<BookFull>,
}

struct Ranoberf;

impl Source for Ranoberf {
	fn new() -> Self {
		set_rate_limit(6, 1, TimeUnit::Seconds);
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
		let Some(q) = trimmed else {
			return fetch_books_page("popular", page);
		};

		let (used_base, envelope) = fetch_all_books_for_search()?;
		let q_lower = q.to_lowercase();
		let mut items = envelope.items;
		items.retain(|it| it.title.to_lowercase().contains(&q_lower));

		let total = items.len();
		let page = page.max(1) as usize;
		let start = (page - 1) * PAGE_SIZE;
		if start >= total {
			return Ok(MangaPageResult::default());
		}
		let end = (start + PAGE_SIZE).min(total);
		let entries: Vec<Manga> = items
			.into_iter()
			.skip(start)
			.take(end - start)
			.map(|item| item.into_manga(&used_base))
			.collect();
		Ok(MangaPageResult {
			entries,
			has_next_page: end < total,
		})
	}

	fn get_manga_update(
		&self,
		manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let slug = manga.key.clone();
		let mut updated = manga;

		if needs_details || needs_chapters {
			let (used_base, doc) = fetch_html_path(&format!("/{slug}"))?;
			let props: BookPagePropsRaw = extract_next_props(&doc)?;
			let Some(mut book) = props.book else {
				return Err(error!("Ранобэ.рф: book missing in page props"));
			};

			let chapters_dto = book.chapters.take();
			if needs_details {
				updated = merge_book_into(book, updated, &used_base);
			}
			if needs_chapters {
				let mut chapters: Vec<Chapter> = chapters_dto
					.unwrap_or_default()
					.into_iter()
					.map(|c| c.into_chapter(&used_base))
					.collect();
				if let Some(first) = chapters.first().and_then(|c| c.chapter_number) {
					if let Some(last) = chapters.last().and_then(|c| c.chapter_number) {
						if first < last {
							chapters.reverse();
						}
					}
				}
				updated.chapters = Some(chapters);
			}
		}

		Ok(updated)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let chapter_path = chapter
			.url
			.as_deref()
			.map(url_to_path)
			.unwrap_or_else(|| format!("/?chapter={}", chapter.key));
		let (_, doc) = fetch_html_path(&chapter_path)?;
		let props: ChapterPageProps = extract_next_props(&doc)?;
		let raw = props
			.chapter
			.and_then(|c| c.extract_text())
			.unwrap_or_default();
		let text = strip_html(&raw);
		if text.is_empty() {
			println!("[ranoberf] empty chapter text for {chapter_path}");
		}
		Ok(alloc::vec![Page {
			content: PageContent::text(text),
			..Default::default()
		}])
	}
}

impl ListingProvider for Ranoberf {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let order = match listing.id.as_str() {
			"rating" => "rating",
			"new" => "new",
			_ => "popular",
		};
		fetch_books_page(order, page)
	}
}

impl Home for Ranoberf {
	fn get_home(&self) -> Result<HomeLayout> {
		let base = base_url();
		let accept = "application/json,text/plain,*/*";
		let orders = ["popular", "rating", "new"];
		let mut reqs = Vec::with_capacity(orders.len());
		for order in orders {
			let url = format!("{base}{}", books_page_path(order, 1));
			reqs.push(build_request(&url, &base, accept)?);
		}

		let mut responses = Request::send_all(reqs).into_iter();
		let decode_batch = |item: Option<core::result::Result<Response, aidoku::imports::net::RequestError>>,
		                    order: &str|
		 -> Result<MangaPageResult> {
			match item {
				Some(Ok(resp)) => {
					let bytes = read_response(resp, &books_page_path(order, 1))?;
					let envelope: CatalogEnvelope = serde_json::from_slice(&bytes)
						.map_err(|e| error!("Ранобэ.рф decode {order}: {e}"))?;
					Ok(envelope_to_page_result(envelope, &base, PAGE_SIZE))
				}
				Some(Err(e)) => Err(error!("Ранобэ.рф request error: {e:?}")),
				None => Err(error!("Ранобэ.рф: empty response")),
			}
		};

		let popular = match decode_batch(responses.next(), "popular") {
			Ok(res) => res.entries,
			Err(_) => fetch_books_page("popular", 1)?.entries,
		};
		let rating = decode_batch(responses.next(), "rating")
			.map(|r| r.entries)
			.unwrap_or_else(|_| {
				fetch_books_page("rating", 1)
					.map(|r| r.entries)
					.unwrap_or_default()
			});
		let newest = decode_batch(responses.next(), "new")
			.map(|r| r.entries)
			.unwrap_or_else(|_| {
				fetch_books_page("new", 1)
					.map(|r| r.entries)
					.unwrap_or_default()
			});

		let big_entries: Vec<Manga> = popular.iter().take(3).cloned().collect();
		let more_popular: Vec<Manga> = popular.into_iter().skip(3).collect();

		let mut components = Vec::with_capacity(4);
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

impl ImageRequestProvider for Ranoberf {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		let base = base_url();
		Ok(Request::get(url)?
			.header("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
			.header("Referer", &base))
	}
}

impl DeepLinkHandler for Ranoberf {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let after = url
			.split("//")
			.nth(1)
			.and_then(|s| s.split('/').nth(1))
			.unwrap_or("");
		let key = after.split(['?', '#']).next().unwrap_or("");
		if key.is_empty() {
			return Ok(None);
		}
		Ok(Some(DeepLinkResult::Manga {
			key: key.to_string(),
		}))
	}
}

register_source!(
	Ranoberf,
	ListingProvider,
	Home,
	ImageRequestProvider,
	DeepLinkHandler
);
