use aidoku::imports::defaults::defaults_get;
use aidoku::{Chapter, ContentRating, Manga, MangaStatus, Viewer};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde::Deserialize;

pub const SITE_URL: &str = "https://ranobehub.org";

fn prefer_english() -> bool {
	defaults_get::<bool>("preferEnglishTitles").unwrap_or(false)
}

pub fn absolutize(url: &str) -> String {
	let trimmed = url.trim();
	if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
		trimmed.to_string()
	} else if let Some(rest) = trimmed.strip_prefix("//") {
		format!("https://{rest}")
	} else if trimmed.starts_with('/') {
		format!("{SITE_URL}{trimmed}")
	} else {
		format!("{SITE_URL}/{trimmed}")
	}
}

pub fn parse_status(status: Option<&str>) -> MangaStatus {
	let lower = status.unwrap_or("").trim().to_lowercase();
	if lower.contains("процесс") || lower.contains("онгоинг") {
		MangaStatus::Ongoing
	} else if lower.contains("заверш") {
		MangaStatus::Completed
	} else if lower.contains("заморож") || lower.contains("приостанов") || lower.contains("пауз") {
		MangaStatus::Hiatus
	} else if lower.contains("брош") || lower.contains("отмен") {
		MangaStatus::Cancelled
	} else {
		MangaStatus::Unknown
	}
}

// --- /api/catalog ---

#[derive(Deserialize, Default)]
pub struct CatalogEnvelope {
	#[serde(default)]
	pub items: Vec<BookDto>,
	#[serde(default)]
	pub page: i32,
	#[serde(default)]
	pub pages: i32,
}

// --- /api/search ---

#[derive(Deserialize, Default)]
pub struct SearchEnvelope {
	#[serde(default)]
	pub books: Vec<BookDto>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BookDto {
	pub id: i64,
	#[serde(default)]
	pub slug: Option<String>,
	#[serde(default)]
	pub title: String,
	#[serde(default)]
	pub original_title: Option<String>,
	#[serde(default)]
	pub description: Option<String>,
	#[serde(default)]
	pub short_description: Option<String>,
	#[serde(default)]
	pub status: Option<String>,
	#[serde(default)]
	pub poster_url: Option<String>,
	#[serde(default)]
	pub tags: Vec<String>,
}

impl BookDto {
	pub fn into_manga(self) -> Manga {
		let id_str = self.id.to_string();
		let title = if prefer_english() {
			self.original_title
				.as_deref()
				.map(str::trim)
				.filter(|s| !s.is_empty())
				.map(ToString::to_string)
				.unwrap_or_else(|| self.title.trim().to_string())
		} else {
			self.title.trim().to_string()
		};
		let title = if title.is_empty() {
			id_str.clone()
		} else {
			title
		};

		let cover = self
			.poster_url
			.as_deref()
			.map(str::trim)
			.filter(|s| !s.is_empty())
			.map(absolutize);

		let url = match self.slug.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
			Some(slug) => format!("{SITE_URL}/ranobe/{}-{slug}", self.id),
			None => format!("{SITE_URL}/ranobe/{}", self.id),
		};

		let description = self
			.description
			.or(self.short_description)
			.map(|s| strip_html(&s))
			.filter(|s| !s.is_empty());

		let tags: Vec<String> = self
			.tags
			.into_iter()
			.map(|t| t.trim().to_string())
			.filter(|t| !t.is_empty())
			.collect();

		Manga {
			key: id_str,
			title,
			cover,
			url: Some(url),
			description,
			tags: if tags.is_empty() { None } else { Some(tags) },
			status: parse_status(self.status.as_deref()),
			viewer: Viewer::Vertical,
			content_rating: ContentRating::Safe,
			..Default::default()
		}
	}
}

// --- /api/books/{id}/chapters ---

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChaptersEnvelope {
	#[serde(default)]
	pub items: Vec<ChapterDto>,
	#[serde(default)]
	pub next_offset: Option<i32>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDto {
	pub id: i64,
	#[serde(default)]
	pub volume: Option<f32>,
	#[serde(default)]
	pub number: Option<f32>,
	#[serde(default)]
	pub title: Option<String>,
	#[serde(default)]
	pub published_at: Option<String>,
	#[serde(default)]
	pub changed_at: Option<String>,
	#[serde(default)]
	pub translation_options: Vec<TranslationOption>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TranslationOption {
	#[serde(default)]
	pub is_default: bool,
	#[serde(default)]
	pub members: Vec<String>,
}

impl ChapterDto {
	pub fn into_chapter(self, book_url: &str) -> Chapter {
		let title = self
			.title
			.map(|s| s.trim().to_string())
			.filter(|s| !s.is_empty());
		let date_uploaded = self
			.published_at
			.as_deref()
			.or(self.changed_at.as_deref())
			.and_then(parse_iso8601);

		let scanlators: Vec<String> = self
			.translation_options
			.iter()
			.find(|opt| opt.is_default)
			.or_else(|| self.translation_options.first())
			.map(|opt| {
				opt.members
					.iter()
					.map(|m| m.trim().to_string())
					.filter(|m| !m.is_empty())
					.collect()
			})
			.unwrap_or_default();

		Chapter {
			key: self.id.to_string(),
			title,
			chapter_number: self.number,
			volume_number: self.volume,
			date_uploaded,
			scanlators: if scanlators.is_empty() {
				None
			} else {
				Some(scanlators)
			},
			url: Some(format!("{}/chapter/{}", book_url.trim_end_matches('/'), self.id)),
			..Default::default()
		}
	}
}

// --- /api/chapters/{id} ---

#[derive(Deserialize, Default)]
pub struct ChapterContentEnvelope {
	#[serde(default)]
	pub chapter: Option<ChapterContent>,
}

#[derive(Deserialize, Default)]
pub struct ChapterContent {
	#[serde(default)]
	pub html: Option<String>,
	#[serde(default)]
	pub text: Option<String>,
}

// --- helpers ---

/// Extract image URLs from `<img ... src="...">` tags in chapter HTML in document order.
pub fn extract_image_urls(html: &str) -> Vec<String> {
	let mut out = Vec::new();
	let mut rest = html;
	while let Some(idx) = rest.find("<img") {
		rest = &rest[idx + 4..];
		let Some(tag_end) = rest.find('>') else {
			break;
		};
		let tag = &rest[..tag_end];
		rest = &rest[tag_end + 1..];

		if let Some(src) = extract_attr(tag, "src") {
			let url = absolutize(src);
			if !url.is_empty() && !out.iter().any(|existing| existing == &url) {
				out.push(url);
			}
		}
	}
	out
}

fn extract_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
	for quote in ['"', '\''] {
		let pattern = format!("{name}={quote}");
		if let Some(pos) = tag.find(&pattern) {
			let after = &tag[pos + pattern.len()..];
			if let Some(end) = after.find(quote) {
				let val = after[..end].trim();
				if !val.is_empty() {
					return Some(val);
				}
			}
		}
	}
	None
}

/// Convert HTML chunk into plain markdown-ish text. Replaces `<p>`/`<br>`/`<h2>` with double
/// newlines, drops other tags, decodes basic entities.
pub fn strip_html(html: &str) -> String {
	let mut out = String::with_capacity(html.len());
	let mut in_tag = false;
	let mut tag_buf = String::new();
	for c in html.chars() {
		if in_tag {
			if c == '>' {
				in_tag = false;
				let lower = tag_buf.to_lowercase();
				let trimmed = lower.trim();
				if trimmed == "p"
					|| trimmed == "/p"
					|| trimmed == "br"
					|| trimmed == "br/"
					|| trimmed == "br /"
					|| trimmed == "h1"
					|| trimmed == "/h1"
					|| trimmed == "h2"
					|| trimmed == "/h2"
					|| trimmed == "h3"
					|| trimmed == "/h3"
				{
					if !out.ends_with("\n\n") {
						if !out.ends_with('\n') {
							out.push('\n');
						}
						out.push('\n');
					}
				}
				tag_buf.clear();
			} else {
				tag_buf.push(c);
			}
		} else if c == '<' {
			in_tag = true;
			tag_buf.clear();
		} else {
			out.push(c);
		}
	}
	let out = out
		.replace("&nbsp;", " ")
		.replace("&amp;", "&")
		.replace("&lt;", "<")
		.replace("&gt;", ">")
		.replace("&quot;", "\"")
		.replace("&#039;", "'")
		.replace("&#39;", "'")
		.replace("&laquo;", "«")
		.replace("&raquo;", "»")
		.replace("&mdash;", "—")
		.replace("&ndash;", "–")
		.replace("&hellip;", "…");
	let mut collapsed = String::with_capacity(out.len());
	let mut newline_run = 0usize;
	for c in out.chars() {
		if c == '\n' {
			newline_run += 1;
			if newline_run <= 2 {
				collapsed.push(c);
			}
		} else {
			newline_run = 0;
			collapsed.push(c);
		}
	}
	collapsed.trim().to_string()
}

fn parse_iso8601(s: &str) -> Option<i64> {
	let s = s.trim();
	if s.len() < 19 {
		return None;
	}
	let year: i64 = s.get(0..4)?.parse().ok()?;
	let month: u32 = s.get(5..7)?.parse().ok()?;
	let day: u32 = s.get(8..10)?.parse().ok()?;
	let hour: i64 = s.get(11..13)?.parse().ok()?;
	let minute: i64 = s.get(14..16)?.parse().ok()?;
	let second: i64 = s.get(17..19)?.parse().ok()?;
	let days = days_from_civil(year, month, day);
	Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

// Howard Hinnant's days_from_civil.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
	let y = if m <= 2 { y - 1 } else { y };
	let era = if y >= 0 { y } else { y - 399 } / 400;
	let yoe = (y - era * 400) as u64;
	let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) as u64 + 2) / 5 + d as u64 - 1;
	let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
	era * 146097 + doe as i64 - 719468
}
