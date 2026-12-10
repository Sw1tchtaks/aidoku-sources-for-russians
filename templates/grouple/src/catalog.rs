//! JSON catalog API (`/api/catalog/search`) used by the redesigned Grouple
//! catalog page. Since late 2026 ReadManga renders `/list` on the client, so
//! the HTML no longer contains `div.tile` cards and the list has to be read
//! from this endpoint instead.

use aidoku::alloc::{String, Vec};
use aidoku::{Manga, MangaStatus};
use alloc::format;
use alloc::string::ToString;
use serde::Deserialize;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct CatalogResponse {
	pub total: i64,
	pub limit: i64,
	pub offset: i64,
	pub list: Option<Vec<CatalogItem>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct CatalogItem {
	pub element_id: Option<ElementId>,
	pub category: Option<CatalogElement>,
	pub name: Option<String>,
	pub pic_url: Option<String>,
	pub elements: Option<Vec<CatalogElement>>,
	pub production_status: Option<String>,
	pub translation_status: Option<String>,
	pub chapters_count: Option<i64>,
	pub description: Option<String>,
	pub rating: Option<Rating>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ElementId {
	pub link_name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct CatalogElement {
	pub type_name: Option<String>,
	pub name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Rating {
	pub rate: Option<f64>,
}

/// Maps the old `/list?sortType=` values to the API's enum.
pub fn api_sort(sort_type: &str) -> &'static str {
	match sort_type {
		"updated" => "DATE_UPDATE",
		"created" => "DATE_CREATE",
		"rate" => "USER_RATING",
		"votes" => "RATING",
		"name" => "NAME",
		_ => "POPULARITY",
	}
}

pub fn status(production: Option<&str>) -> MangaStatus {
	match production.unwrap_or_default() {
		"PROGRESS" | "STARTED" => MangaStatus::Ongoing,
		"FINISHED" => MangaStatus::Completed,
		"POSTPONED" | "FROZEN" | "PAUSED" => MangaStatus::Hiatus,
		"CANCELED" | "CANCELLED" => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

pub fn to_manga(item: CatalogItem, base_url: &str) -> Option<Manga> {
	let link = item
		.element_id
		.as_ref()
		.and_then(|e| e.link_name.as_ref())
		.filter(|s| !s.is_empty())?;
	let key = format!("/{link}");
	let title = item.name.clone().unwrap_or_default();

	let mut tags: Vec<String> = Vec::new();
	if let Some(rate) = item.rating.as_ref().and_then(|r| r.rate).filter(|r| *r > 0.0) {
		// API gives 0..10 with many decimals; show one digit like the site.
		let tenths = (rate * 10.0 + 0.5) as i64;
		tags.push(format!("★ {}.{}", tenths / 10, tenths % 10));
	}
	if let Some(count) = item.chapters_count.filter(|c| *c > 0) {
		tags.push(format!("{count} глав"));
	}
	let mut push_tag = |name: &str| {
		let name = name.trim();
		if !name.is_empty() && !tags.iter().any(|t| t == name) {
			tags.push(name.to_string());
		}
	};
	if let Some(name) = item.category.as_ref().and_then(|c| c.name.as_deref()) {
		push_tag(name);
	}
	for el in item.elements.iter().flatten() {
		if matches!(el.type_name.as_deref(), Some("genre") | Some("tag")) {
			if let Some(name) = el.name.as_deref() {
				push_tag(name);
			}
		}
	}

	Some(Manga {
		url: Some(format!("{base_url}{key}")),
		key,
		title,
		cover: item.pic_url.clone().filter(|s| !s.is_empty()),
		description: item.description.clone().filter(|s| !s.trim().is_empty()),
		tags: if tags.is_empty() { None } else { Some(tags) },
		status: status(item.production_status.as_deref()),
		..Default::default()
	})
}
