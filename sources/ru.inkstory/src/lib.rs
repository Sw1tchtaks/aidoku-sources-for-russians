#![no_std]
extern crate alloc;

use aidoku::helpers::uri::encode_uri_component;
use aidoku::imports::canvas::ImageRef;
use aidoku::imports::defaults::{DefaultValue, defaults_get, defaults_set};
use aidoku::imports::net::{Request, Response, TimeUnit, set_rate_limit};
use aidoku::prelude::*;
use aidoku::{
	Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, FilterValue, HashMap, Home,
	HomeComponent, HomeComponentValue, HomeLayout, ImageRequestProvider, ImageResponse, Link,
	Listing, ListingKind, ListingProvider, Manga, MangaPageResult, MangaStatus, Page, PageContent,
	PageContext, PageImageProcessor, Result, Source, Viewer, WebLoginHandler,
	alloc::{String, Vec},
};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::ToString;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

const DEFAULT_BASE_URL: &str = "https://inkstory.net";
const DEFAULT_API_URL: &str = "https://api.inuko.me";
const SERVICE_NAME: &str = "inkstory";
const IMAGE_HOST: &str = "static.inuko.me";
const IMAGE_KEY: &[u8] = b"UySkp0BzPhwlvP2V";
const STORED_COOKIE_KEY: &str = "inkstory.cookie";
const PAGE_SIZE: usize = 20;
const HOME_FEATURED_COUNT: usize = 3;
const HOME_SCROLLER_COUNT: usize = 18;

const FN_CATALOGUE: &str = "5e920c6f2538a89f74b8cc297001d862340f690c4684e8ab6c14522960998b2e";
const FN_BOOK: &str = "f1eb190aebb53f98ebd70df7ef5ec57105819b52503dba8d8943811d2bced2f2";
const FN_CHAPTERS: &str = "1c9d8e028fe5eab8c867ee5fc39b0a75acc20270c6cecf479cfd582404e947bc";
const FN_CHAPTER: &str = "c342d30c43b5931eec428542eb9d2bf68431a41a046ae931929f8f018d7f5505";

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogueResponse {
	#[serde(default)]
	total: i32,
	#[serde(default)]
	books: Vec<Book>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Book {
	id: Option<String>,
	slug: String,
	poster: Option<String>,
	status: Option<String>,
	content_status: Option<String>,
	name: LocalizedName,
	description: Option<String>,
	labels: Option<Vec<Label>>,
	relations: Option<Vec<Relation>>,
	country: Option<String>,
	year: Option<i32>,
	formats: Option<Vec<String>>,
	chapters_count: Option<i32>,
	average_rating: Option<f32>,
}

#[derive(Clone, Default, Deserialize)]
struct LocalizedName {
	ru: Option<String>,
	en: Option<String>,
	original: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
struct Label {
	name: Option<String>,
	kind: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
struct Relation {
	#[serde(rename = "type")]
	kind: Option<String>,
	publisher: Option<Publisher>,
}

#[derive(Clone, Default, Deserialize)]
struct Publisher {
	name: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FeedItem {
	book: Book,
	#[serde(default)]
	chapters: Vec<ApiChapter>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChapterListResponse {
	#[serde(default)]
	chapters: Vec<ApiChapter>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiChapter {
	id: String,
	name: Option<String>,
	title: Option<String>,
	number: Option<f32>,
	volume: Option<f32>,
	publisher_names: Option<String>,
	created_at: Option<String>,
	updated_at: Option<String>,
	formated_date: Option<String>,
}

#[derive(Default, Deserialize)]
struct ChapterDetail {
	#[serde(default)]
	pages: Vec<PageImage>,
}

#[derive(Default, Deserialize)]
struct PageImage {
	image: String,
	index: Option<i32>,
}

struct InkStory;

impl Source for InkStory {
	fn new() -> Self {
		set_rate_limit(8, 1, TimeUnit::Seconds);
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		_filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let Some(q) = query.as_deref().map(str::trim).filter(|q| !q.is_empty()) else {
			return fetch_catalogue("viewsCount", "desc", None, None, page);
		};
		if q.contains("/content/") {
			if let Some(slug) = content_slug(q) {
				if let Ok(book) = fetch_book(&slug) {
					return Ok(MangaPageResult {
						entries: alloc::vec![book_to_manga(book)],
						has_next_page: false,
					});
				}
			}
		}
		if page > 1 {
			return fetch_catalogue("viewsCount", "desc", None, Some(q), page);
		}
		search_first_page(q)
	}

	fn get_manga_update(
		&self,
		manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let slug = manga.key.clone();
		let mut updated = manga;

		let book = if needs_details || needs_chapters {
			Some(fetch_book(&slug)?)
		} else {
			None
		};

		if needs_details {
			if let Some(book_ref) = book.as_ref() {
				updated = book_to_manga(book_ref.clone());
			}
		}

		if needs_chapters {
			let book_id = book
				.as_ref()
				.and_then(|b| b.id.clone())
				.ok_or_else(|| error!("InkStory: не удалось получить ID тайтла"))?;
			let list: ChapterListResponse =
				call_server_fn(FN_CHAPTERS, Value::String(book_id))?;
			updated.chapters = Some(
				list.chapters
					.into_iter()
					.map(|c| chapter_to_chapter(c, &slug))
					.collect(),
			);
		}

		Ok(updated)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let mut pages = call_server_fn::<ChapterDetail>(
			FN_CHAPTER,
			json!({
				"id": chapter.key,
				"createView": false,
			}),
		)?
		.pages;
		pages.sort_by_key(|p| p.index.unwrap_or(0));
		Ok(pages
			.into_iter()
			.map(|p| Page {
				content: PageContent::url(p.image),
				..Default::default()
			})
			.collect())
	}
}

impl ListingProvider for InkStory {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		match listing.id.as_str() {
			"popular_day" => fetch_catalogue("viewsDayCount", "desc", None, None, page),
			"popular_week" => fetch_catalogue("viewsWeekCount", "desc", None, None, page),
			"popular_month" => fetch_catalogue("viewsMonthCount", "desc", None, None, page),
			"popular_all" => fetch_catalogue("viewsCount", "desc", None, None, page),
			"latest_updates" => fetch_update_feed(page),
			"latest_titles" => fetch_catalogue("createdAt", "desc", None, None, page),
			"manga" => fetch_catalogue("viewsWeekCount", "desc", Some("JAPAN"), None, page),
			"manhwa" => fetch_catalogue("viewsWeekCount", "desc", Some("KOREA"), None, page),
			"manhua" => fetch_catalogue("viewsWeekCount", "desc", Some("CHINA"), None, page),
			_ => fetch_catalogue("viewsWeekCount", "desc", None, None, page),
		}
	}
}

impl Home for InkStory {
	fn get_home(&self) -> Result<HomeLayout> {
		let batch1 = alloc::vec![
			build_server_fn_request(
				FN_CATALOGUE,
				build_catalogue_input(
					"viewsDayCount",
					"desc",
					None,
					None,
					1,
					HOME_FEATURED_COUNT + HOME_SCROLLER_COUNT,
				),
			)?,
			build_server_fn_request(
				FN_CATALOGUE,
				build_catalogue_input("viewsWeekCount", "desc", None, None, 1, HOME_SCROLLER_COUNT),
			)?,
			build_api_request(&update_feed_url(1, HOME_SCROLLER_COUNT))?,
			build_server_fn_request(
				FN_CATALOGUE,
				build_catalogue_input("createdAt", "desc", None, None, 1, HOME_SCROLLER_COUNT),
			)?,
			build_server_fn_request(
				FN_CATALOGUE,
				build_catalogue_input("createdAt", "desc", Some("JAPAN"), None, 1, HOME_SCROLLER_COUNT),
			)?,
			build_server_fn_request(
				FN_CATALOGUE,
				build_catalogue_input(
					"latestChapterAt",
					"desc",
					Some("KOREA"),
					None,
					1,
					HOME_SCROLLER_COUNT,
				),
			)?,
			build_server_fn_request(
				FN_CATALOGUE,
				build_catalogue_input(
					"latestChapterAt",
					"desc",
					Some("CHINA"),
					None,
					1,
					HOME_SCROLLER_COUNT,
				),
			)?,
		];

		let mut responses = Request::send_all(batch1).into_iter();

		let day = match responses.next() {
			Some(Ok(resp)) => parse_server_fn_response::<CatalogueResponse>(resp)?.books,
			Some(Err(err)) => return Err(err.into()),
			None => return Err(error!("InkStory: пустой ответ каталога")),
		};

		let parse_cat_books = |item: Option<core::result::Result<Response, aidoku::imports::net::RequestError>>| -> Vec<Book> {
			item.and_then(|res| res.ok())
				.and_then(|resp| parse_server_fn_response::<CatalogueResponse>(resp).ok())
				.map(|cat| cat.books)
				.unwrap_or_default()
		};

		let week = parse_cat_books(responses.next());
		let feed_url = update_feed_url(1, HOME_SCROLLER_COUNT);
		let updates = responses
			.next()
			.and_then(|res| res.ok())
			.and_then(|resp| parse_api_response::<Vec<FeedItem>>(resp, &feed_url).ok())
			.map(|items| items.into_iter().map(feed_item_to_manga).collect())
			.unwrap_or_default();
		let latest = parse_cat_books(responses.next());
		let manga = parse_cat_books(responses.next());
		let manhwa = parse_cat_books(responses.next());
		let manhua = parse_cat_books(responses.next());

		let featured_fallbacks: Vec<Book> = day.iter().take(HOME_FEATURED_COUNT).cloned().collect();
		let mut detail_reqs = Vec::with_capacity(featured_fallbacks.len());
		for book in &featured_fallbacks {
			if let Ok(req) = build_server_fn_request(
				FN_BOOK,
				json!({
					"slug": book.slug,
					"createView": false,
				}),
			) {
				detail_reqs.push(req);
			}
		}

		let featured: Vec<Manga> = if detail_reqs.len() == featured_fallbacks.len() && !detail_reqs.is_empty() {
			Request::send_all(detail_reqs)
				.into_iter()
				.zip(featured_fallbacks)
				.map(|(res, fallback)| {
					let detailed = res
						.ok()
						.and_then(|resp| parse_server_fn_response::<Book>(resp).ok());
					featured_book_to_manga(detailed.unwrap_or(fallback))
				})
				.collect()
		} else {
			featured_fallbacks
				.into_iter()
				.map(featured_book_to_manga)
				.collect()
		};

		let more_day: Vec<Manga> = day
			.into_iter()
			.skip(HOME_FEATURED_COUNT)
			.take(HOME_SCROLLER_COUNT)
			.map(book_to_manga)
			.collect();

		let mut components = Vec::with_capacity(8);
		if !featured.is_empty() {
			components.push(HomeComponent {
				title: Some("Популярное".to_string()),
				subtitle: Some("За день".to_string()),
				value: HomeComponentValue::BigScroller {
					entries: featured,
					auto_scroll_interval: Some(8.0),
				},
			});
		}
		push_scroller(
			&mut components,
			"popular_day",
			"Ещё популярное",
			"Продолжение дневного топа",
			more_day,
		);
		push_scroller(
			&mut components,
			"popular_week",
			"Читают за неделю",
			"Живой недельный топ",
			week.into_iter().map(book_to_manga).collect(),
		);
		push_scroller(
			&mut components,
			"latest_updates",
			"Последние обновления",
			"Свежие главы",
			updates,
		);
		push_scroller(
			&mut components,
			"latest_titles",
			"Новинки",
			"Недавно добавленные тайтлы",
			latest.into_iter().map(book_to_manga).collect(),
		);
		push_scroller(
			&mut components,
			"manga",
			"Манга",
			"Японские тайтлы",
			manga.into_iter().map(book_to_manga).collect(),
		);
		push_scroller(
			&mut components,
			"manhwa",
			"Манхва",
			"Корейские тайтлы",
			manhwa.into_iter().map(book_to_manga).collect(),
		);
		push_scroller(
			&mut components,
			"manhua",
			"Маньхуа",
			"Китайские тайтлы",
			manhua.into_iter().map(book_to_manga).collect(),
		);
		Ok(HomeLayout { components })
	}
}

impl ImageRequestProvider for InkStory {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		let base = base_url();
		let req = Request::get(&url)?
			.header(
				"Accept",
				"image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8",
			)
			.header("Accept-Language", "ru,en;q=0.9")
			.header("Referer", &format!("{base}/"))
			.header("Sec-Fetch-Dest", "image")
			.header("Sec-Fetch-Mode", "no-cors")
			.header("Sec-Fetch-Site", "cross-site");
		Ok(req)
	}
}

impl PageImageProcessor for InkStory {
	fn process_page_image(
		&self,
		response: ImageResponse,
		_context: Option<PageContext>,
	) -> Result<ImageRef> {
		let is_xor = response
			.request
			.url
			.as_deref()
			.map(is_xor_image)
			.unwrap_or(false);
		if !is_xor {
			return Ok(response.image);
		}
		let mut data = response.image.data();
		if data.is_empty() {
			return Ok(response.image);
		}
		for (i, byte) in data.iter_mut().enumerate() {
			*byte ^= IMAGE_KEY[i % IMAGE_KEY.len()];
		}
		Ok(ImageRef::new(&data))
	}
}

impl WebLoginHandler for InkStory {
	fn handle_web_login(&self, _key: String, cookies: HashMap<String, String>) -> Result<bool> {
		if cookies.is_empty() {
			return Ok(false);
		}
		let has_verified_cookie = cookies.iter().any(|(name, value)| {
			let lower = name.to_lowercase();
			if lower.contains("anubis")
				|| lower.contains("verification")
				|| lower.starts_with("__ddg")
			{
				return false;
			}
			lower.contains("auth")
				|| lower.contains("token")
				|| lower.contains("session")
				|| lower.contains("access")
				|| lower.contains("refresh")
				|| lower.contains("user")
				|| value.starts_with("eyJ")
		});
		if !has_verified_cookie {
			println!(
				"[inkstory] login: {} cookies, waiting for site verification/auth cookie",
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
		println!("[inkstory] login: stored {} cookies", cookies.len());
		Ok(true)
	}
}

impl DeepLinkHandler for InkStory {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		if let Some(slug) = content_slug(&url) {
			return Ok(Some(DeepLinkResult::Manga { key: slug }));
		}
		Ok(None)
	}
}

fn base_url() -> String {
	trim_url(defaults_get::<String>("baseUrl").unwrap_or_else(|| DEFAULT_BASE_URL.to_string()))
}

fn api_base_url() -> String {
	let configured = trim_url(
		defaults_get::<String>("apiUrl").unwrap_or_else(|| DEFAULT_API_URL.to_string()),
	);
	if configured.contains("api.inkstory.net") || configured.is_empty() {
		DEFAULT_API_URL.to_string()
	} else {
		configured
	}
}

fn trim_url(mut url: String) -> String {
	while url.ends_with('/') {
		url.pop();
	}
	url
}

fn api_url(path: &str) -> String {
	format!("{}{}", api_base_url(), path)
}

fn site_url(path: &str) -> String {
	format!("{}{}", base_url(), path)
}

fn api_page(page: i32) -> i32 {
	(page - 1).max(0)
}

fn stored_cookie() -> Option<String> {
	defaults_get::<String>(STORED_COOKIE_KEY).filter(|s| !s.trim().is_empty())
}

fn manual_cookies() -> Option<String> {
	defaults_get::<String>("manualCookies").filter(|s| !s.trim().is_empty())
}

fn auth_token() -> Option<String> {
	defaults_get::<String>("authToken").filter(|s| !s.trim().is_empty())
}

fn build_request(url: &str, accept: &str) -> Result<Request> {
	let base = base_url();
	// Do not override User-Agent: Aidoku injects WKWebView's User-Agent automatically
	// when the header is omitted, keeping it consistent with WebView cookies.
	let mut req = Request::get(url)?
		.header("Accept", accept)
		.header("Accept-Language", "ru,en;q=0.9")
		.header("Referer", &format!("{base}/"));
	match (manual_cookies(), stored_cookie()) {
		(Some(m), Some(c)) => req = req.header("Cookie", &format!("{m}; {c}")),
		(Some(m), None) => req = req.header("Cookie", &m),
		(None, Some(c)) => req = req.header("Cookie", &c),
		(None, None) => {}
	}
	if let Some(token) = auth_token() {
		req = req.header("Authorization", &format!("Bearer {token}"));
	}
	Ok(req)
}

fn build_server_fn_request(fn_id: &str, data: Value) -> Result<Request> {
	let payload = seroval_payload(&data);
	let url = site_url(&format!(
		"/_serverFn/{fn_id}?payload={}",
		encode_uri_component(&payload)
	));
	Ok(build_request(&url, "application/json")?
		.header("x-tsr-serverFn", "true")
		.header("Sec-Fetch-Dest", "empty")
		.header("Sec-Fetch-Mode", "cors")
		.header("Sec-Fetch-Site", "same-origin"))
}

fn parse_server_fn_response<T: DeserializeOwned>(response: Response) -> Result<T> {
	let status = response.status_code();
	let bytes = response.get_data()?;
	if bytes_look_like_html(&bytes) {
		return Err(error!(
			"InkStory требует проверку браузера (HTTP {status}). Откройте Настройки → InkStory → «Войти через WebView» и дождитесь загрузки сайта, либо вставьте Cookies из браузера."
		));
	}
	if !(200..400).contains(&status) {
		let preview = preview(&bytes);
		return Err(error!("InkStory HTTP {status}: {preview}"));
	}
	let root: Value = serde_json::from_slice(&bytes).map_err(|e| {
		let preview = preview(&bytes);
		error!("InkStory decode error: {e}; body: {preview}")
	})?;
	let result = decode_server_fn_result(&root)?
		.ok_or_else(|| error!("InkStory: не найдено"))?;
	serde_json::from_value(result).map_err(|e| error!("InkStory parse error: {e}"))
}

fn call_server_fn<T: DeserializeOwned>(fn_id: &str, data: Value) -> Result<T> {
	parse_server_fn_response(build_server_fn_request(fn_id, data)?.send()?)
}

fn build_api_request(url: &str) -> Result<Request> {
	Ok(build_request(url, "application/json,text/plain,*/*")?
		.header("X-Service-Name", SERVICE_NAME))
}

fn parse_api_response<T: DeserializeOwned>(response: Response, url: &str) -> Result<T> {
	let status = response.status_code();
	let bytes = response.get_data()?;
	if !(200..400).contains(&status) {
		let preview = preview(&bytes);
		return Err(error!("InkStory API HTTP {status}: {preview}"));
	}
	serde_json::from_slice(&bytes).map_err(|e| {
		let preview = preview(&bytes);
		error!("InkStory API decode {url}: {e}; body: {preview}")
	})
}

fn fetch_api_json<T: DeserializeOwned>(url: &str) -> Result<T> {
	parse_api_response(build_api_request(url)?.send()?, url)
}

fn bytes_look_like_html(bytes: &[u8]) -> bool {
	let trimmed = bytes
		.iter()
		.skip_while(|b| b.is_ascii_whitespace())
		.take(16)
		.copied()
		.collect::<Vec<_>>();
	trimmed.starts_with(b"<")
}

fn preview(bytes: &[u8]) -> String {
	let n = bytes.len().min(200);
	String::from_utf8_lossy(&bytes[..n]).into_owned()
}

fn fetch_book(slug: &str) -> Result<Book> {
	call_server_fn(
		FN_BOOK,
		json!({
			"slug": slug,
			"createView": false,
		}),
	)
}

fn build_catalogue_input(
	sort: &str,
	order_by: &str,
	country: Option<&str>,
	search: Option<&str>,
	page: i32,
	size: usize,
) -> Value {
	let mut map = Map::new();
	map.insert("size".to_string(), json!(size));
	map.insert("page".to_string(), json!(api_page(page)));
	map.insert("sort".to_string(), json!(sort));
	map.insert("orderBy".to_string(), json!(order_by));
	map.insert(
		"readingRestriction".to_string(),
		json!(["NONE", "AUTHORIZED_ONLY", "LIBRARY_ONLY"]),
	);
	if let Some(q) = search {
		map.insert("search".to_string(), json!(q));
	}
	if let Some(c) = country {
		map.insert("country".to_string(), json!([c]));
	}
	Value::Object(map)
}

fn fetch_catalogue(
	sort: &str,
	order_by: &str,
	country: Option<&str>,
	search: Option<&str>,
	page: i32,
) -> Result<MangaPageResult> {
	let input = build_catalogue_input(sort, order_by, country, search, page, PAGE_SIZE);
	let response: CatalogueResponse = call_server_fn(FN_CATALOGUE, input)?;
	let has_next_page = (page as usize) * PAGE_SIZE < (response.total.max(0) as usize);
	Ok(MangaPageResult {
		entries: response.books.into_iter().map(book_to_manga).collect(),
		has_next_page,
	})
}

fn search_first_page(query: &str) -> Result<MangaPageResult> {
	let cat_req = build_server_fn_request(
		FN_CATALOGUE,
		build_catalogue_input("viewsCount", "desc", None, Some(query), 1, PAGE_SIZE),
	)?;
	let slug_candidate = slugify_ascii(query);

	let (catalogue, direct_book) = if let Some(slug) = slug_candidate {
		let book_req = build_server_fn_request(
			FN_BOOK,
			json!({
				"slug": slug,
				"createView": false,
			}),
		)?;
		let mut responses = Request::send_all(alloc::vec![cat_req, book_req]).into_iter();
		let cat = match responses.next() {
			Some(Ok(resp)) => parse_server_fn_response::<CatalogueResponse>(resp)?,
			Some(Err(err)) => return Err(err.into()),
			None => return Err(error!("InkStory: пустой ответ поиска")),
		};
		let book = responses
			.next()
			.and_then(|res| res.ok())
			.and_then(|resp| parse_server_fn_response::<Book>(resp).ok());
		(cat, book)
	} else {
		let cat = parse_server_fn_response::<CatalogueResponse>(cat_req.send()?)?;
		(cat, None)
	};

	let has_next_page = PAGE_SIZE < (catalogue.total.max(0) as usize);
	let mut books = catalogue.books;

	if let Some(book) = direct_book {
		books.retain(|b| b.slug != book.slug);
		books.insert(0, book);
	}

	let q_lower = query.to_lowercase();
	if !books.is_empty() && !books.iter().any(|b| book_matches_query_exact(b, &q_lower)) {
		if let Some(first_id) = books.first().and_then(|b| b.id.clone()) {
			if let Ok(related) = call_server_fn::<CatalogueResponse>(
				FN_CATALOGUE,
				json!({
					"size": 10,
					"page": 0,
					"relatedBookId": first_id,
					"search": query,
				}),
			) {
				let mut prepend = Vec::new();
				for rel_book in related.books {
					if !books.iter().any(|b| b.slug == rel_book.slug)
						&& !prepend.iter().any(|b: &Book| b.slug == rel_book.slug)
					{
						prepend.push(rel_book);
					}
				}
				if !prepend.is_empty() {
					prepend.extend(books);
					books = prepend;
				}
			}
		}
	}

	Ok(MangaPageResult {
		entries: books.into_iter().map(book_to_manga).collect(),
		has_next_page,
	})
}

fn slugify_ascii(query: &str) -> Option<String> {
	if !query.is_ascii() {
		return None;
	}
	let mut slug = String::with_capacity(query.len());
	let mut last_dash = true;
	for byte in query.bytes() {
		if byte.is_ascii_alphanumeric() {
			slug.push((byte as char).to_ascii_lowercase());
			last_dash = false;
		} else if !last_dash {
			slug.push('-');
			last_dash = true;
		}
	}
	while slug.ends_with('-') {
		slug.pop();
	}
	if slug.len() >= 3 { Some(slug) } else { None }
}

fn book_matches_query_exact(book: &Book, query_lower: &str) -> bool {
	if book.slug.to_lowercase() == query_lower {
		return true;
	}
	[
		book.name.ru.as_deref(),
		book.name.en.as_deref(),
		book.name.original.as_deref(),
	]
	.into_iter()
	.flatten()
	.any(|title| title.trim().to_lowercase() == query_lower)
}

fn update_feed_url(page: i32, size: usize) -> String {
	api_url(&format!(
		"/v2/chapter-update-feed?serviceName={SERVICE_NAME}&onlyBorderChapters=true&sort=updatedAt%2Cdesc&page={}&size={size}",
		api_page(page)
	))
}

fn fetch_update_feed(page: i32) -> Result<MangaPageResult> {
	if let Ok(items) = fetch_update_items(page) {
		let entries = items
			.into_iter()
			.map(feed_item_to_manga)
			.collect::<Vec<_>>();
		return Ok(MangaPageResult {
			has_next_page: entries.len() >= PAGE_SIZE,
			entries,
		});
	}
	fetch_catalogue("latestChapterAt", "desc", None, None, page)
}

fn fetch_update_items(page: i32) -> Result<Vec<FeedItem>> {
	fetch_api_json(&update_feed_url(page, PAGE_SIZE))
}

fn featured_book_to_manga(book: Book) -> Manga {
	let mut meta_parts = Vec::new();
	if let Some(rating) = book.average_rating.filter(|r| *r > 0.0) {
		meta_parts.push(format!("★ {rating:.2}"));
	}
	if let Some(country) = book.country.as_deref().and_then(country_label) {
		meta_parts.push(country.to_string());
	}
	if let Some(year) = book.year.filter(|y| *y > 0) {
		meta_parts.push(format!("{year}"));
	}
	if let Some(count) = book.chapters_count.filter(|c| *c > 0) {
		meta_parts.push(format!("{count} глав"));
	}
	let meta_line = meta_parts.join(" · ");

	let mut manga = book_to_manga(book);
	if manga.authors.is_none() && !meta_line.is_empty() {
		manga.authors = Some(alloc::vec![meta_line.clone()]);
	}
	if manga.description.is_none() && !meta_line.is_empty() {
		manga.description = Some(meta_line);
	}
	manga
}

fn book_to_manga(book: Book) -> Manga {
	let title = best_name(&book.name).unwrap_or_else(|| book.slug.clone());
	let viewer = viewer_for(&book);
	let mut tags = Vec::new();
	if let Some(rating) = book.average_rating.filter(|r| *r > 0.0) {
		tags.push(format!("★ {rating:.2}"));
	}
	if let Some(country) = book.country.as_deref().and_then(country_label) {
		tags.push(country.to_string());
	}
	if let Some(count) = book.chapters_count.filter(|c| *c > 0) {
		tags.push(format!("{count} глав"));
	}
	if let Some(labels) = book.labels {
		let mut extra = Vec::new();
		for label in labels {
			if label.kind.as_deref() == Some("ADULT") {
				continue;
			}
			let Some(name) = label.name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
				continue;
			};
			if label.kind.as_deref() == Some("GENRE") {
				if !tags.contains(&name) {
					tags.push(name);
				}
			} else if !extra.contains(&name) {
				extra.push(name);
			}
		}
		for name in extra {
			if !tags.contains(&name) {
				tags.push(name);
			}
		}
	}

	let authors = book
		.relations
		.as_deref()
		.map(|r| extract_relation_names(r, "AUTHOR"))
		.filter(|v| !v.is_empty());
	let artists = book
		.relations
		.as_deref()
		.map(|r| extract_relation_names(r, "ARTIST"))
		.filter(|v| !v.is_empty());

	Manga {
		key: book.slug.clone(),
		title,
		cover: book.poster,
		artists,
		authors,
		url: Some(site_url(&format!("/content/{}", book.slug))),
		description: book
			.description
			.as_deref()
			.and_then(clean_description),
		status: map_status(book.status.as_deref()),
		content_rating: map_content_rating(book.content_status.as_deref()),
		viewer,
		tags: if tags.is_empty() { None } else { Some(tags) },
		..Default::default()
	}
}

fn clean_description(raw: &str) -> Option<String> {
	let mut out = String::new();
	for line in raw.lines() {
		let trimmed = line.trim();
		if trimmed.is_empty() {
			continue;
		}
		if !out.is_empty() {
			out.push('\n');
		}
		out.push_str(trimmed);
	}
	if out.is_empty() { None } else { Some(out) }
}

fn extract_relation_names(relations: &[Relation], target_kind: &str) -> Vec<String> {
	let mut out = Vec::new();
	for rel in relations {
		if rel.kind.as_deref() != Some(target_kind) {
			continue;
		}
		if let Some(name) = rel
			.publisher
			.as_ref()
			.and_then(|p| p.name.as_deref())
			.map(|s| s.trim())
			.filter(|s| !s.is_empty())
		{
			let s = name.to_string();
			if !out.contains(&s) {
				out.push(s);
			}
		}
	}
	out
}

fn feed_item_to_manga(item: FeedItem) -> Manga {
	let mut manga = book_to_manga(item.book);
	let latest = item.chapters.first().and_then(|c| {
		c.title
			.clone()
			.or_else(|| c.name.clone())
			.or_else(|| c.number.map(|n| format!("Глава {}", trim_number(n))))
	});
	let mut tags = manga.tags.take().unwrap_or_default();
	if let Some(latest) = latest {
		tags.insert(0, latest);
	}
	manga.tags = if tags.is_empty() { None } else { Some(tags) };
	manga
}

fn best_name(name: &LocalizedName) -> Option<String> {
	name.ru
		.as_ref()
		.or(name.en.as_ref())
		.or(name.original.as_ref())
		.map(|s| s.trim().to_string())
		.filter(|s| !s.is_empty())
}

fn country_label(country: &str) -> Option<&'static str> {
	match country {
		"JAPAN" => Some("Манга"),
		"KOREA" => Some("Манхва"),
		"CHINA" => Some("Маньхуа"),
		_ => None,
	}
}

fn viewer_for(book: &Book) -> Viewer {
	if book
		.formats
		.as_ref()
		.map(|formats| formats.iter().any(|f| f == "WEBTOON"))
		.unwrap_or(false)
	{
		return Viewer::Webtoon;
	}
	match book.country.as_deref() {
		Some("KOREA") | Some("CHINA") => Viewer::Webtoon,
		_ => Viewer::RightToLeft,
	}
}

fn map_status(status: Option<&str>) -> MangaStatus {
	match status {
		Some("ONGOING") | Some("ANNOUNCE") => MangaStatus::Ongoing,
		Some("FINISHED") | Some("COMPLETED") | Some("DONE") => MangaStatus::Completed,
		Some("HIATUS") | Some("PAUSED") | Some("FROZEN") => MangaStatus::Hiatus,
		Some("DROPPED") | Some("CANCELLED") => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

fn map_content_rating(status: Option<&str>) -> ContentRating {
	match status {
		Some("PORNOGRAPHIC") | Some("EROTIC") | Some("EXPLICIT") | Some("ADULT") => {
			ContentRating::NSFW
		}
		Some("UNSAFE") | Some("SUGGESTIVE") | Some("QUESTIONABLE") => ContentRating::Suggestive,
		_ => ContentRating::Safe,
	}
}

fn chapter_to_chapter(chapter: ApiChapter, slug: &str) -> Chapter {
	let scanlators = chapter
		.publisher_names
		.as_deref()
		.map(|raw| {
			raw.split(',')
				.map(|s| s.trim())
				.filter(|s| !s.is_empty())
				.map(|s| s.to_string())
				.collect::<Vec<_>>()
		})
		.filter(|v| !v.is_empty());

	let title = chapter
		.title
		.clone()
		.or_else(|| chapter.name.clone())
		.or_else(|| chapter.number.map(|n| format!("Глава {}", trim_number(n))));

	Chapter {
		key: chapter.id.clone(),
		title,
		chapter_number: chapter.number,
		volume_number: chapter.volume,
		date_uploaded: chapter
			.created_at
			.as_deref()
			.or(chapter.updated_at.as_deref())
			.or(chapter.formated_date.as_deref())
			.and_then(parse_iso_datetime),
		scanlators,
		url: Some(site_url(&format!("/content/{slug}/{}", chapter.id))),
		..Default::default()
	}
}

fn trim_number(n: f32) -> String {
	let whole = n as i32;
	if (n - whole as f32).abs() < 0.001 {
		format!("{whole}")
	} else {
		format!("{n}")
	}
}

fn parse_iso_datetime(s: &str) -> Option<i64> {
	if s.len() < 10 {
		return None;
	}
	let year: i64 = s.get(0..4)?.parse().ok()?;
	let month: u32 = s.get(5..7)?.parse().ok()?;
	let day: u32 = s.get(8..10)?.parse().ok()?;
	let hour: i64 = s.get(11..13).and_then(|v| v.parse().ok()).unwrap_or(0);
	let minute: i64 = s.get(14..16).and_then(|v| v.parse().ok()).unwrap_or(0);
	let second: i64 = s.get(17..19).and_then(|v| v.parse().ok()).unwrap_or(0);
	Some(days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
	let y = if m <= 2 { y - 1 } else { y };
	let era = if y >= 0 { y } else { y - 399 } / 400;
	let yoe = (y - era * 400) as u64;
	let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) as u64 + 2) / 5 + d as u64 - 1;
	let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
	era * 146097 + doe as i64 - 719468
}

fn is_xor_image(url: &str) -> bool {
	let without_scheme = url
		.strip_prefix("https://")
		.or_else(|| url.strip_prefix("http://"))
		.unwrap_or(url);
	let Some((host, path)) = without_scheme.split_once('/') else {
		return false;
	};
	if host != IMAGE_HOST {
		return false;
	}
	let path_clean = path.split('?').next().unwrap_or(path);
	let last_segment = path_clean.rsplit('/').next().unwrap_or("");
	let stem = last_segment
		.rsplit_once('.')
		.map(|(s, _)| s)
		.unwrap_or(last_segment);
	stem.len() == 36 && stem.as_bytes().get(14) == Some(&b'x')
}

// TanStack Start server function payloads use seroval node trees.
fn seroval_payload(data: &Value) -> String {
	let mut next_id: i64 = 0;
	let wrapped = json!({ "data": data });
	let root = seroval_encode_node(&wrapped, &mut next_id);
	json!({
		"t": root,
		"f": 127,
		"m": [],
	})
	.to_string()
}

fn seroval_encode_node(value: &Value, next_id: &mut i64) -> Value {
	match value {
		Value::Object(map) => {
			let id = *next_id;
			*next_id += 1;
			let mut keys = Vec::with_capacity(map.len());
			let mut vals = Vec::with_capacity(map.len());
			for (k, v) in map {
				keys.push(Value::String(k.clone()));
				vals.push(seroval_encode_node(v, next_id));
			}
			json!({
				"t": 10,
				"i": id,
				"p": {
					"k": keys,
					"v": vals,
				},
				"o": 0,
			})
		}
		Value::Array(items) => {
			let id = *next_id;
			*next_id += 1;
			let encoded = items
				.iter()
				.map(|item| seroval_encode_node(item, next_id))
				.collect::<Vec<_>>();
			json!({
				"t": 9,
				"i": id,
				"a": encoded,
				"o": 0,
			})
		}
		Value::Null => json!({ "t": 2, "s": 0 }),
		Value::Bool(b) => json!({ "t": 2, "s": if *b { 2 } else { 3 } }),
		Value::Number(n) => json!({ "t": 0, "s": n }),
		Value::String(s) => json!({ "t": 1, "s": seroval_escape(s) }),
	}
}

fn decode_server_fn_result(root: &Value) -> Result<Option<Value>> {
	let props = root
		.get("p")
		.and_then(|v| v.as_object())
		.ok_or_else(|| error!("InkStory: некорректный ответ сервера"))?;
	let keys = props
		.get("k")
		.and_then(|v| v.as_array())
		.ok_or_else(|| error!("InkStory: отсутствуют ключи ответа"))?;
	let values = props
		.get("v")
		.and_then(|v| v.as_array())
		.ok_or_else(|| error!("InkStory: отсутствуют значения ответа"))?;

	let mut refs = BTreeMap::new();

	let result_idx = keys
		.iter()
		.position(|k| k.as_str() == Some("result"))
		.ok_or_else(|| error!("InkStory: отсутствует поле result"))?;
	let result_node = values
		.get(result_idx)
		.ok_or_else(|| error!("InkStory: пустой результат"))?;
	let result = seroval_decode_node(result_node, &mut refs, 0)?;
	if !result.is_null() {
		return Ok(Some(result));
	}

	if let Some(error_idx) = keys.iter().position(|k| k.as_str() == Some("error")) {
		if let Some(error_node) = values.get(error_idx) {
			let is_not_found = error_node.get("t").and_then(|v| v.as_i64()) == Some(10)
				&& error_node
					.get("p")
					.and_then(|p| p.get("k"))
					.and_then(|k| k.as_array())
					.map(|arr| arr.iter().any(|k| k.as_str() == Some("isNotFound")))
					.unwrap_or(false);
			if is_not_found {
				return Ok(None);
			}
		}
	}

	Err(error!("InkStory: ошибка сервера"))
}

fn seroval_decode_node(
	node: &Value,
	refs: &mut BTreeMap<i64, Value>,
	depth: usize,
) -> Result<Value> {
	if depth > 80 {
		return Ok(Value::Null);
	}
	let node_type = node
		.get("t")
		.and_then(|v| v.as_i64())
		.ok_or_else(|| error!("InkStory: неизвестный узел seroval"))?;

	let value = match node_type {
		0 => node.get("s").cloned().unwrap_or(Value::Null),
		1 => {
			let s = node.get("s").and_then(|v| v.as_str()).unwrap_or_default();
			Value::String(seroval_unescape(s))
		}
		2 => match node.get("s").and_then(|v| v.as_i64()) {
			Some(2) => Value::Bool(true),
			Some(3) => Value::Bool(false),
			_ => Value::Null,
		},
		4 => {
			let id = node.get("i").and_then(|v| v.as_i64()).unwrap_or(-1);
			return Ok(refs.get(&id).cloned().unwrap_or(Value::Null));
		}
		5 => node.get("s").cloned().unwrap_or(Value::Null),
		9 => {
			let items = node
				.get("a")
				.and_then(|v| v.as_array())
				.map(|arr| {
					arr.iter()
						.map(|item| seroval_decode_node(item, refs, depth + 1))
						.collect::<Result<Vec<_>>>()
				})
				.transpose()?
				.unwrap_or_default();
			Value::Array(items)
		}
		10 | 11 => {
			let mut out = Map::new();
			if let Some(props) = node.get("p").and_then(|v| v.as_object()) {
				let keys = props.get("k").and_then(|v| v.as_array());
				let vals = props.get("v").and_then(|v| v.as_array());
				if let (Some(keys), Some(vals)) = (keys, vals) {
					for (k, v) in keys.iter().zip(vals.iter()) {
						if let Some(key_str) = k.as_str() {
							out.insert(
								key_str.to_string(),
								seroval_decode_node(v, refs, depth + 1)?,
							);
						}
					}
				}
			}
			Value::Object(out)
		}
		_ => Value::Null,
	};

	if let Some(id) = node.get("i").and_then(|v| v.as_i64()) {
		refs.insert(id, value.clone());
	}
	Ok(value)
}

fn seroval_escape(input: &str) -> String {
	let mut out = String::with_capacity(input.len());
	for ch in input.chars() {
		match ch {
			'"' => out.push_str("\\\""),
			'\\' => out.push_str("\\\\"),
			'\n' => out.push_str("\\n"),
			'\r' => out.push_str("\\r"),
			'\u{0008}' => out.push_str("\\b"),
			'\t' => out.push_str("\\t"),
			'\u{000C}' => out.push_str("\\f"),
			'<' => out.push_str("\\x3C"),
			'\u{2028}' => out.push_str("\\u2028"),
			'\u{2029}' => out.push_str("\\u2029"),
			_ => out.push(ch),
		}
	}
	out
}

fn seroval_unescape(input: &str) -> String {
	let mut out = String::with_capacity(input.len());
	let mut chars = input.chars().peekable();
	while let Some(ch) = chars.next() {
		if ch != '\\' {
			out.push(ch);
			continue;
		}
		match chars.next() {
			Some('"') => out.push('"'),
			Some('\\') => out.push('\\'),
			Some('n') => out.push('\n'),
			Some('r') => out.push('\r'),
			Some('b') => out.push('\u{0008}'),
			Some('t') => out.push('\t'),
			Some('f') => out.push('\u{000C}'),
			Some('x') => {
				let h1 = chars.next();
				let h2 = chars.next();
				if h1 == Some('3') && (h2 == Some('C') || h2 == Some('c')) {
					out.push('<');
				} else {
					out.push_str("\\x");
					if let Some(c) = h1 {
						out.push(c);
					}
					if let Some(c) = h2 {
						out.push(c);
					}
				}
			}
			Some('u') => {
				let mut hex = String::with_capacity(4);
				for _ in 0..4 {
					if let Some(c) = chars.next() {
						hex.push(c);
					}
				}
				match hex.as_str() {
					"2028" => out.push('\u{2028}'),
					"2029" => out.push('\u{2029}'),
					_ => {
						out.push_str("\\u");
						out.push_str(&hex);
					}
				}
			}
			Some(other) => {
				out.push('\\');
				out.push(other);
			}
			None => out.push('\\'),
		}
	}
	out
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

fn content_slug(url: &str) -> Option<String> {
	let after = url.split("/content/").nth(1)?;
	let slug = after.split('/').next()?.split('?').next()?.split('#').next()?;
	if slug.is_empty() {
		None
	} else {
		Some(slug.to_string())
	}
}

register_source!(
	InkStory,
	ListingProvider,
	Home,
	ImageRequestProvider,
	PageImageProcessor,
	WebLoginHandler,
	DeepLinkHandler
);
