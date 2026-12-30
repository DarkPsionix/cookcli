//! The pages that list recipes: the front page, the whole collection, a category and a cuisine.
//!
//! A category is a folder at the top of the collection. A cuisine is read from the recipes'
//! `cuisine` metadata, which people write in many ways: see [`Cuisine`].

use crate::web::builders::{
    build_tree_inside, cook_recipe_paths, count_recipes_tree, folder_picture, get_image_path,
    natural_cmp, prune_subtree, recipe_item, with_nutrition, PathError,
};
use crate::web::language::FeatureFlags;
use crate::web::tags::tag_slug;
use crate::web::templates::{
    Breadcrumb, BrowseEntry, BrowseTemplate, HomeTemplate, NewLinks, RecipeItem, RecipesTemplate,
    TodaysMenu, Tr,
};
use crate::web::viewer::Viewer;
use anyhow::Result;
use camino::Utf8Path;
use chrono::Datelike;
use cooklang_find::RecipeTree;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use unic_langid::LanguageIdentifier;

/// What every listing page needs.
pub struct ListingInput<'a> {
    pub base_path: &'a Utf8Path,
    pub url_prefix: &'a str,
    pub lang: LanguageIdentifier,
    pub static_mode: bool,
    pub repo_url: Option<String>,
    pub features: FeatureFlags,
    pub viewer: Viewer,
    /// A directory under `base_path` to leave out of the listing: the output
    /// of `cook build web`, which holds copies of the recipes it renders.
    pub exclude: Option<&'a Utf8Path>,
}

/// How many recipes the front page shows after the one of the day.
const LATEST: usize = 3;
/// How many cuisines the front page links to; the rest are on their page.
const HOME_CUISINES: usize = 10;
/// How many names tell what a category or a cuisine holds.
const SUB_NAMES: usize = 3;

/// A cuisine, and the region of it when the metadata names one: `Italian (Sicily)`,
/// `Italy · Naples` and `Lebanese / street food` all read as a cuisine then a region.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cuisine {
    pub name: String,
    pub region: Option<String>,
}

impl Cuisine {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text
            .split(['(', ')', '/', '·', ',', ';'])
            .map(str::trim)
            .filter(|part| !part.is_empty());
        let name = capitalized(without_the_word(parts.next()?));
        Some(Cuisine {
            name,
            region: parts.next().map(str::to_string),
        })
    }

    /// Its page: `/cuisine/<slug>`. Spellings that differ only by case share it.
    pub fn slug(&self) -> String {
        tag_slug(&self.name)
    }

    /// "Italian · Sicily".
    pub fn label(&self) -> String {
        match &self.region {
            Some(region) => format!("{} · {region}", self.name),
            None => self.name.clone(),
        }
    }

    /// Its region, or its name without one: what a card says on the cuisine's own page.
    pub fn place(&self) -> &str {
        self.region.as_deref().unwrap_or(&self.name)
    }
}

/// `cuisine française` and `Italian cuisine` without the word the key already says.
fn without_the_word(name: &str) -> &str {
    const WORD: &str = "cuisine";
    let is_word = |part: &str| part.eq_ignore_ascii_case(WORD);
    match name.split_once(' ') {
        Some((first, rest)) if is_word(first) => rest.trim(),
        _ => match name.rsplit_once(' ') {
            Some((rest, last)) if is_word(last) => rest.trim(),
            _ => name,
        },
    }
}

fn capitalized(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The sum of a preparation and a cooking time, such as `1 h 15`, or `None` when either cannot be
/// read with certainty.
pub(crate) fn total_time(prep: &str, cook: &str) -> Option<String> {
    let total = minutes(prep)?.checked_add(minutes(cook)?)?;
    Some(match (total / 60, total % 60) {
        (0, min) => format!("{min} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, min) => format!("{hours} h {min:02}"),
    })
}

/// `1 hour 15 min`, `1 heure 15 minutes` or `1h30` in minutes. A range or a word that is not a
/// unit gives `None`.
fn minutes(text: &str) -> Option<u32> {
    let text = text.to_lowercase();
    let mut rest = text.trim();
    let mut total = 0u32;
    let mut after_hours = false;
    let mut found = false;
    while !rest.is_empty() {
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let number: u32 = rest[..digits].parse().ok()?;
        rest = rest[digits..].trim_start();
        let letters = rest.len() - rest.trim_start_matches(|c: char| c.is_alphabetic()).len();
        let unit = &rest[..letters];
        let value = match unit {
            "h" | "hr" | "hrs" | "hour" | "hours" | "heure" | "heures" => {
                after_hours = true;
                number.checked_mul(60)?
            }
            "m" | "mn" | "min" | "mins" | "minute" | "minutes" => number,
            // `1h30`.
            "" if after_hours && rest.is_empty() => number,
            _ => return None,
        };
        total = total.checked_add(value)?;
        found = true;
        rest = rest[letters..].trim_start_matches('.').trim_start();
    }
    found.then_some(total)
}

impl ListingInput<'_> {
    /// The recipe tree of `sub_path`, or of the whole collection.
    fn tree(&self, sub_path: Option<&str>) -> Result<RecipeTree> {
        let dir = match sub_path {
            Some(p) => {
                // On the server `p` comes straight from the `/directory/{*path}` URL.
                if !crate::util::is_safe_relative_path(p) {
                    return Err(PathError::Invalid(p.to_string()).into());
                }
                self.base_path.join(p)
            }
            None => self.base_path.to_path_buf(),
        };
        // A static site is built by its owner from their own collection and
        // links; the server publishes, so it lists nothing that resolves out.
        let mut tree = if self.static_mode {
            cooklang_find::build_tree(&dir)
        } else {
            build_tree_inside(self.base_path, &dir)
        }
        .map_err(|e| match e {
            cooklang_find::tree::TreeError::DirectoryNotFound(_)
            | cooklang_find::tree::TreeError::NotADirectory(_) => {
                PathError::NotFound(format!("Failed to build recipe tree: {e}")).into()
            }
            _ => anyhow::anyhow!("Failed to build recipe tree: {e}"),
        })?;
        if let Some(dir) = self.exclude {
            prune_subtree(&mut tree, dir);
        }
        Ok(tree)
    }

    /// The card of a recipe of `folder`, which is empty at the root.
    fn card(
        &self,
        name: &str,
        recipe: &cooklang_find::RecipeEntry,
        folder: Option<&str>,
    ) -> RecipeItem {
        // The URL uses the file stem, not the tree key, which may be a title.
        let stem = recipe
            .file_name()
            .map(|f| {
                f.trim_end_matches(".cook")
                    .trim_end_matches(".menu")
                    .to_string()
            })
            .unwrap_or_else(|| name.to_string());
        with_nutrition(
            recipe_item(
                self.base_path,
                self.url_prefix,
                name,
                join(folder, &stem),
                recipe,
            ),
            recipe,
            &self.lang,
            self.features.standard(),
        )
    }

    /// Every recipe and menu of `tree`, whatever its folder, by name.
    fn all_cards(&self, tree: &RecipeTree) -> Vec<RecipeItem> {
        fn walk(
            input: &ListingInput<'_>,
            tree: &RecipeTree,
            folder: Option<&str>,
            out: &mut Vec<RecipeItem>,
        ) {
            for (name, child) in &tree.children {
                if !child.children.is_empty() {
                    walk(input, child, Some(&join(folder, name)), out);
                } else if let Some(recipe) = &child.recipe {
                    out.push(input.card(name, recipe, folder));
                }
            }
        }
        let mut out = Vec::new();
        walk(self, tree, None, &mut out);
        sort_by_name(&mut out);
        out
    }

    fn new_links(&self, folder: Option<&str>) -> NewLinks {
        let prefix = self.url_prefix;
        let filename = |sep| {
            folder.map_or_else(String::new, |p| {
                format!("{sep}filename={}%2F", urlencoding::encode(p))
            })
        };
        NewLinks {
            recipe: format!("{prefix}/new{}", filename('?')),
            menu: format!("{prefix}/new?kind=menu{}", filename('&')),
            plan: format!("{prefix}/new?kind=plan{}", filename('&')),
        }
    }

    /// The pick happens on the server (`/random`), so a static site has no
    /// button; neither does a folder with nothing but menus in it.
    fn random_url(&self, tree: &RecipeTree, folder: Option<&str>) -> Option<String> {
        let prefix = self.url_prefix;
        (!self.static_mode && !cook_recipe_paths(tree).is_empty()).then(|| match folder {
            Some(p) => format!("{prefix}/random/{}", crate::util::encode_url_path(p)),
            None => format!("{prefix}/random"),
        })
    }

    fn todays_menu(&self) -> Option<TodaysMenu> {
        // The date search follows links; on the server a menu it finds
        // outside the collection must not be linked from the front page.
        crate::web::menus::find_todays_menu(self.base_path, self.exclude).filter(|menu| {
            self.static_mode
                || crate::util::inside_collection(
                    self.base_path,
                    &self.base_path.join(&menu.menu_path),
                )
        })
    }

    fn page_url(&self, page: &str) -> String {
        let ext = if self.static_mode { ".html" } else { "" };
        format!(
            "{}/{}{ext}",
            self.url_prefix,
            crate::util::encode_url_path(page)
        )
    }

    /// The top folders, by name, with the cuisines each holds.
    fn categories(&self, items: &[RecipeItem], current: Option<&str>) -> Vec<BrowseEntry> {
        let mut found: BTreeMap<&str, Vec<&RecipeItem>> = BTreeMap::new();
        for item in items {
            if let Some(category) = &item.category {
                found.entry(category).or_default().push(item);
            }
        }
        let mut entries: Vec<BrowseEntry> = found
            .into_iter()
            .map(|(name, items)| BrowseEntry {
                name: name.to_string(),
                href: self.page_url(&format!("directory/{name}")),
                count: items.len(),
                sub: cuisine_names(&items, " · "),
                current: current == Some(name),
            })
            .collect();
        entries.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        entries
    }

    /// The cuisines, those with the most recipes first, with their regions and categories.
    fn cuisines(&self, items: &[RecipeItem], current: Option<&str>) -> Vec<BrowseEntry> {
        let mut entries: Vec<(String, BrowseEntry)> = by_cuisine(items)
            .into_iter()
            .map(|(slug, items)| {
                let mut sub = regions(&items);
                sub.extend(most_common(
                    items.iter().filter_map(|item| item.category.as_deref()),
                ));
                sub.truncate(SUB_NAMES);
                let entry = BrowseEntry {
                    // Those that differ by case were grouped: any of them will do.
                    name: items[0]
                        .cuisine
                        .as_ref()
                        .map(|c| c.name.clone())
                        .unwrap_or_default(),
                    href: self.page_url(&format!("cuisine/{slug}")),
                    count: items.len(),
                    sub: sub.join(" · "),
                    current: current == Some(slug.as_str()),
                };
                (slug, entry)
            })
            .collect();
        entries.sort_by(|(_, a), (_, b)| {
            b.count
                .cmp(&a.count)
                .then_with(|| natural_cmp(&a.name, &b.name))
        });
        entries.into_iter().map(|(_, entry)| entry).collect()
    }
}

fn join(folder: Option<&str>, name: &str) -> String {
    match folder {
        Some(folder) => format!("{folder}/{name}"),
        None => name.to_string(),
    }
}

fn sort_by_name(items: &mut [RecipeItem]) {
    items.sort_by(|a, b| natural_cmp(&a.name, &b.name).then_with(|| a.path.cmp(&b.path)));
}

/// The recipes that name a cuisine, under its slug.
fn by_cuisine(items: &[RecipeItem]) -> BTreeMap<String, Vec<&RecipeItem>> {
    let mut found: BTreeMap<String, Vec<&RecipeItem>> = BTreeMap::new();
    for item in items {
        if let Some(slug) = item.cuisine.as_ref().map(Cuisine::slug) {
            if !slug.is_empty() {
                found.entry(slug).or_default().push(item);
            }
        }
    }
    found
}

/// `names` without repeats, the most frequent first.
fn most_common<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for name in names {
        *counts.entry(name).or_default() += 1;
    }
    let mut names: Vec<(&str, usize)> = counts.into_iter().collect();
    names.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    names
        .into_iter()
        .map(|(name, _)| name.to_string())
        .collect()
}

fn cuisine_names(items: &[&RecipeItem], separator: &str) -> String {
    let mut names = most_common(
        items
            .iter()
            .filter_map(|item| Some(item.cuisine.as_ref()?.name.as_str())),
    );
    names.truncate(SUB_NAMES);
    names.join(separator)
}

fn regions(items: &[&RecipeItem]) -> Vec<String> {
    most_common(
        items
            .iter()
            .filter_map(|item| item.cuisine.as_ref()?.region.as_deref()),
    )
}

/// The front page: a recipe that changes each day, the latest ones, and the ways into the
/// collection.
pub fn build_home(input: ListingInput<'_>) -> Result<HomeTemplate> {
    let tree = input.tree(None)?;
    let items = input.all_cards(&tree);
    let categories = input.categories(&items, None);
    let mut cuisines = input.cuisines(&items, None);
    let cuisine_count = cuisines.len();
    cuisines.truncate(HOME_CUISINES);

    let day = chrono::Local::now().date_naive().num_days_from_ce();
    let featured = recipe_of_the_day(&items, day.unsigned_abs() as usize).cloned();
    let mut latest: Vec<&RecipeItem> = items
        .iter()
        .filter(|item| !item.is_menu)
        .filter(|item| featured.as_ref().is_none_or(|f| f.path != item.path))
        .collect();
    latest.sort_by_key(|item| std::cmp::Reverse(item.created_at.or(item.modified_at)));
    let latest = latest.into_iter().take(LATEST).cloned().collect();

    Ok(HomeTemplate {
        active: "home".to_string(),
        featured,
        latest,
        count: items.len(),
        categories,
        cuisines,
        cuisine_count,
        todays_menu: input.todays_menu(),
        new_links: input.new_links(None),
        tr: Tr::new(input.lang),
        prefix: input.url_prefix.to_string(),
        static_mode: input.static_mode,
        repo_url: input.repo_url,
        features: input.features,
        viewer: input.viewer,
    })
}

/// One recipe a day, in turn, among those with a picture when there are any.
fn recipe_of_the_day(items: &[RecipeItem], day: usize) -> Option<&RecipeItem> {
    let recipes = || items.iter().filter(|item| !item.is_menu);
    let pictured: Vec<_> = recipes().filter(|item| item.image_path.is_some()).collect();
    let choices = if pictured.is_empty() {
        recipes().collect()
    } else {
        pictured
    };
    (!choices.is_empty()).then(|| choices[day % choices.len()])
}

/// `/recipes`: every recipe and menu of the collection.
pub fn build_catalogue(input: ListingInput<'_>) -> Result<RecipesTemplate> {
    let tree = input.tree(None)?;
    let items = input.all_cards(&tree);
    Ok(RecipesTemplate {
        active: "recipes".to_string(),
        count: items.len(),
        categories: input.categories(&items, None),
        new_links: Some(input.new_links(None)),
        random_recipe_url: input.random_url(&tree, None),
        items,
        tr: Tr::new(input.lang),
        prefix: input.url_prefix.to_string(),
        static_mode: input.static_mode,
        repo_url: input.repo_url,
        features: input.features,
        viewer: input.viewer,
    })
}

/// The folder `sub_path`, beside the list of categories, or the first category.
pub fn build_directory(input: ListingInput<'_>, sub_path: Option<&str>) -> Result<BrowseTemplate> {
    // Read first: a folder that does not exist has no page.
    let asked = sub_path.map(|p| input.tree(Some(p))).transpose()?;
    let root = input.tree(None)?;
    let all = input.all_cards(&root);
    let tr = Tr::new(input.lang.clone());

    let first = input
        .categories(&all, None)
        .into_iter()
        .next()
        .map(|entry| entry.name);
    let folder = sub_path.map(str::to_string).or(first);
    let entries = input.categories(&all, folder.as_deref().and_then(|p| p.split('/').next()));
    let tree = match (asked, &folder) {
        (Some(tree), _) => Some(tree),
        (None, Some(p)) => Some(input.tree(Some(p))?),
        (None, None) => None,
    };

    let mut folders = Vec::new();
    let mut items = Vec::new();
    let mut detail = String::new();
    let mut count = 0;
    if let Some(tree) = &tree {
        for (name, child) in &tree.children {
            if !child.children.is_empty() {
                folders.push(folder_item(&input, folder.as_deref(), name, child));
            } else if let Some(recipe) = &child.recipe {
                items.push(input.card(name, recipe, folder.as_deref()));
            }
        }
        count = count_recipes_tree(tree).unwrap_or(0);
        let below: Vec<RecipeItem> = input.all_cards(tree);
        let names = cuisine_names(&below.iter().collect::<Vec<_>>(), ", ");
        if !names.is_empty() {
            detail = format!("{}: {names}", tr.t("browse-cuisines"));
        }
    }
    sort_by_name(&mut folders);
    sort_by_name(&mut items);

    let breadcrumbs = folder
        .iter()
        .flat_map(|p| p.split('/'))
        .scan(String::new(), |path, segment| {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(segment);
            Some(Breadcrumb {
                name: segment.to_string(),
                path: path.clone(),
            })
        })
        .collect::<Vec<_>>();

    Ok(BrowseTemplate {
        active: "categories".to_string(),
        title: tr.t("nav-categories"),
        eyebrow: tr.tn("categories-count", &entries.len()),
        entries,
        current_name: breadcrumbs
            .last()
            .map(|crumb| crumb.name.clone())
            .unwrap_or_default(),
        detail,
        breadcrumbs,
        folders,
        items,
        count,
        new_links: Some(input.new_links(folder.as_deref())),
        random_recipe_url: tree
            .as_ref()
            .and_then(|tree| input.random_url(tree, folder.as_deref())),
        tr,
        prefix: input.url_prefix.to_string(),
        static_mode: input.static_mode,
        repo_url: input.repo_url,
        features: input.features,
        viewer: input.viewer,
    })
}

/// A folder inside the one a page shows, with its picture.
fn folder_item(
    input: &ListingInput<'_>,
    parent: Option<&str>,
    name: &str,
    tree: &RecipeTree,
) -> RecipeItem {
    let path = join(parent, name);
    let image_path = folder_picture(&tree.path)
        // A linked picture pointing out of the collection is not served
        // (#698), so do not show a broken card for it.
        .filter(|pic| input.static_mode || crate::util::inside_collection(input.base_path, pic))
        .and_then(|pic| get_image_path(input.base_path, input.url_prefix, pic.into_string()));
    RecipeItem {
        name: name.to_string(),
        category: None,
        path,
        is_directory: true,
        count: count_recipes_tree(tree),
        description: None,
        cuisine: None,
        tags: Vec::new(),
        nutrition_kcal: None,
        nutrition_ring: None,
        image_path,
        is_menu: false,
        modified_at: None,
        created_at: None,
        folder: None,
        time: None,
        servings: None,
        difficulty: None,
    }
}

/// The recipes of the cuisine `requested` names, beside the list of cuisines, or those of the one
/// with the most recipes. A cuisine no recipe has gives a page without recipes.
pub fn build_cuisine(input: ListingInput<'_>, requested: Option<&str>) -> Result<BrowseTemplate> {
    let tree = input.tree(None)?;
    let all = input.all_cards(&tree);
    let tr = Tr::new(input.lang.clone());
    let slug = match requested {
        Some(name) => Some(tag_slug(name)),
        None => input
            .cuisines(&all, None)
            .first()
            .map(|entry| tag_slug(&entry.name)),
    };
    let entries = input.cuisines(&all, slug.as_deref());
    let found = slug
        .as_ref()
        .and_then(|slug| by_cuisine(&all).remove(slug))
        .unwrap_or_default();
    let regions = regions(&found).join(", ");
    let detail = if regions.is_empty() {
        String::new()
    } else {
        format!("{}: {regions}", tr.t("browse-regions"))
    };
    Ok(BrowseTemplate {
        active: "cuisines".to_string(),
        title: tr.t("nav-cuisines"),
        eyebrow: tr.tn("cuisines-count", &entries.len()),
        current_name: entries
            .iter()
            .find(|entry| entry.current)
            .map(|entry| entry.name.clone())
            .or(requested.map(str::to_string))
            .unwrap_or_default(),
        entries,
        detail,
        breadcrumbs: Vec::new(),
        folders: Vec::new(),
        count: found.len(),
        items: found.into_iter().cloned().collect(),
        new_links: None,
        random_recipe_url: None,
        tr,
        prefix: input.url_prefix.to_string(),
        static_mode: input.static_mode,
        repo_url: input.repo_url,
        features: input.features,
        viewer: input.viewer,
    })
}

/// The slugs of the cuisines of `tree`: the static site writes a page for each.
pub fn cuisine_slugs(input: &ListingInput<'_>) -> Result<Vec<String>> {
    let items = input.all_cards(&input.tree(None)?);
    Ok(by_cuisine(&items).into_keys().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cuisine(text: &str) -> (String, Option<String>) {
        let cuisine = Cuisine::parse(text).unwrap();
        (cuisine.name, cuisine.region)
    }

    #[test]
    fn a_cuisine_may_name_a_region() {
        assert_eq!(cuisine("Italian"), ("Italian".into(), None));
        assert_eq!(
            cuisine("Italienne (Sicile)"),
            ("Italienne".into(), Some("Sicile".into()))
        );
        assert_eq!(
            cuisine("Italie · Naples"),
            ("Italie".into(), Some("Naples".into()))
        );
        assert_eq!(
            cuisine("libanaise / street-food"),
            ("Libanaise".into(), Some("street-food".into()))
        );
    }

    #[test]
    fn spellings_of_a_cuisine_share_a_page() {
        for text in ["Française", "française", "cuisine française"] {
            assert_eq!(Cuisine::parse(text).unwrap().slug(), "française");
        }
        assert_eq!(Cuisine::parse("Thai cuisine").unwrap().name, "Thai");
        assert_eq!(Cuisine::parse(" / "), None);
    }

    #[test]
    fn times_add_up_when_both_are_clear() {
        assert_eq!(
            total_time("15 minutes", "20 min").as_deref(),
            Some("35 min")
        );
        assert_eq!(
            total_time("45 minutes", "1 heure 15 minutes").as_deref(),
            Some("2 h")
        );
        assert_eq!(total_time("1h30", "35 min.").as_deref(), Some("2 h 05"));
        assert_eq!(total_time("10 à 15 minutes", "20 min"), None);
        assert_eq!(total_time("overnight", "20 min"), None);
        assert_eq!(total_time("15", "20"), None);
    }
}
