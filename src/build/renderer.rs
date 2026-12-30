use crate::build::links::relative_prefix;
use crate::build::writer::write_html;
use crate::web::browse::{self, ListingInput};
use crate::web::builders::{
    build_family_page, build_recipe_template, RecipeBuildInput, RecipeBuildOutput,
};
use crate::web::language::FeatureFlags;
use crate::web::tags::{build_tag_template, build_tags_template, group_by_tag, TagsBuildInput};
use anyhow::Result;
use askama::Template;
use camino::{Utf8Path, Utf8PathBuf};
use unic_langid::LanguageIdentifier;

/// Render the pages that list the whole collection: `index.html`, `recipes.html`,
/// `categories.html`, `cuisines.html` and one `cuisine/<slug>.html` per cuisine. Returns the
/// paths of all but the index.
pub fn render_listings(
    source: &Utf8Path,
    output: &Utf8Path,
    base_url: Option<&str>,
    repo_url: Option<&str>,
    lang: &LanguageIdentifier,
    features: FeatureFlags,
) -> Result<Vec<String>> {
    let input = |prefix| listing_input(source, output, prefix, repo_url, lang, features);
    // They all sit at the root, so one prefix serves the four.
    let prefix = compute_prefix(base_url, Utf8Path::new("index.html"));
    let mut written = Vec::new();
    for (page, html) in [
        ("index.html", browse::build_home(input(&prefix))?.render()?),
        (
            "recipes.html",
            browse::build_catalogue(input(&prefix))?.render()?,
        ),
        (
            "categories.html",
            browse::build_directory(input(&prefix), None)?.render()?,
        ),
        (
            "cuisines.html",
            browse::build_cuisine(input(&prefix), None)?.render()?,
        ),
    ] {
        write_html(output, Utf8Path::new(page), &html)?;
        written.push(page.to_string());
    }
    written.remove(0);

    // A slug holds no `/`, so every cuisine page sits one folder down.
    let prefix = compute_prefix(base_url, Utf8Path::new("cuisine/index.html"));
    for slug in browse::cuisine_slugs(&input(&prefix))? {
        let page = format!("cuisine/{slug}.html");
        let html = browse::build_cuisine(input(&prefix), Some(&slug))?.render()?;
        write_html(output, Utf8Path::new(&page), &html)?;
        written.push(page);
    }
    Ok(written)
}

/// Render one directory listing page.
#[allow(clippy::too_many_arguments)]
pub fn render_directory(
    source: &Utf8Path,
    output: &Utf8Path,
    sub_path: &str,
    base_url: Option<&str>,
    repo_url: Option<&str>,
    lang: &LanguageIdentifier,
    features: FeatureFlags,
) -> Result<()> {
    let relpath = Utf8PathBuf::from(format!("directory/{sub_path}.html"));
    let prefix = compute_prefix(base_url, &relpath);
    let input = listing_input(source, output, &prefix, repo_url, lang, features);
    let html = browse::build_directory(input, Some(sub_path))?.render()?;
    write_html(output, &relpath, &html)
}

fn listing_input<'a>(
    source: &'a Utf8Path,
    output: &'a Utf8Path,
    url_prefix: &'a str,
    repo_url: Option<&str>,
    lang: &LanguageIdentifier,
    features: FeatureFlags,
) -> ListingInput<'a> {
    ListingInput {
        base_path: source,
        url_prefix,
        lang: lang.clone(),
        static_mode: true,
        repo_url: repo_url.map(String::from),
        features,
        viewer: Default::default(),
        exclude: Some(output),
    }
}

/// Render `tags.html` and one `tag/<slug>.html` per tag of `tree`, which is
/// already pruned of the output directory. Returns the slugs written.
pub fn render_tags(
    source: &Utf8Path,
    output: &Utf8Path,
    tree: &cooklang_find::RecipeTree,
    base_url: Option<&str>,
    repo_url: Option<&str>,
    lang: &LanguageIdentifier,
    features: FeatureFlags,
) -> Result<Vec<String>> {
    let input = |prefix| TagsBuildInput {
        url_prefix: prefix,
        lang: lang.clone(),
        static_mode: true,
        repo_url: repo_url.map(String::from),
        features,
        viewer: Default::default(),
    };

    // A slug holds no `/`, so every tag page sits one folder down and one
    // prefix serves the pictures of all their cards.
    let tag_prefix = compute_prefix(base_url, Utf8Path::new("tag/index.html"));
    let groups = group_by_tag(tree, source, &tag_prefix);

    // The index sits a folder up, so its covers need pictures from its own
    // prefix, unless the site has an absolute base URL.
    let relpath = Utf8PathBuf::from("tags.html");
    let prefix = compute_prefix(base_url, &relpath);
    let index_groups = (prefix != tag_prefix).then(|| group_by_tag(tree, source, &prefix));
    let html =
        build_tags_template(input(&prefix), index_groups.as_deref().unwrap_or(&groups)).render()?;
    write_html(output, &relpath, &html)?;

    let mut slugs = Vec::with_capacity(groups.len());
    for group in &groups {
        let relpath = Utf8PathBuf::from(format!("tag/{}.html", group.slug));
        let html = build_tag_template(input(&tag_prefix), &group.slug, &groups).render()?;
        write_html(output, &relpath, &html)?;
        slugs.push(group.slug.clone());
    }
    Ok(slugs)
}

fn compute_prefix(base_url: Option<&str>, relpath: &Utf8Path) -> String {
    match base_url {
        Some(b) => b.trim_end_matches('/').to_string(),
        None => relative_prefix(relpath),
    }
}

/// What the builders take to make the page of a recipe of a static site. `recipe_path` is
/// extension-less, so template URLs (e.g. the .cook download link) match the server convention
/// without doubling the extension.
fn recipe_input<'a>(
    source: &'a Utf8Path,
    url_prefix: &'a str,
    recipe_path: &'a str,
    aisle_path: Option<&'a Utf8PathBuf>,
    lang: &LanguageIdentifier,
    repo_url: Option<&str>,
    features: FeatureFlags,
) -> RecipeBuildInput<'a> {
    RecipeBuildInput {
        base_path: source,
        url_prefix,
        recipe_path,
        aisle_path,
        scale: 1.0,
        servings: None,
        lang: lang.clone(),
        static_mode: true,
        repo_url: repo_url.map(String::from),
        features,
        viewer: Default::default(),
    }
}

/// Render a single recipe (or menu) page.
///
/// Both `recipe/<path>.html` and `menu/<path>.html` sit at the same depth in
/// the output tree, so the page-relative `prefix` is identical regardless of
/// which one we end up writing. We render once and pick the destination path
/// based on whether the entry turned out to be a menu.
#[allow(clippy::too_many_arguments)]
pub fn render_recipe(
    source: &Utf8Path,
    output: &Utf8Path,
    recipe_relpath: &str,
    aisle_path: Option<&Utf8PathBuf>,
    base_url: Option<&str>,
    repo_url: Option<&str>,
    lang: &LanguageIdentifier,
    features: FeatureFlags,
) -> Result<()> {
    let trimmed = recipe_relpath
        .trim_end_matches(".cook")
        .trim_end_matches(".menu");
    let provisional = Utf8PathBuf::from(format!("recipe/{trimmed}.html"));
    let prefix = compute_prefix(base_url, &provisional);

    let kind = build_recipe_template(recipe_input(
        source, &prefix, trimmed, aisle_path, lang, repo_url, features,
    ))?;

    match kind {
        RecipeBuildOutput::Recipe(t) => {
            let html = t.render()?;
            write_html(output, &provisional, &html)?;
            // The pages of the metadata the recipe page only shows a chip of. They sit deeper in
            // the tree than the recipe, so each has a prefix of its own.
            for family in crate::web::family_renderers::PAGE_FAMILIES {
                let page_path = Utf8PathBuf::from(format!("detail/{family}/{trimmed}.html"));
                let page_prefix = compute_prefix(base_url, &page_path);
                if let Some(page) = build_family_page(
                    recipe_input(
                        source,
                        &page_prefix,
                        trimmed,
                        aisle_path,
                        lang,
                        repo_url,
                        features,
                    ),
                    family,
                )? {
                    write_html(output, &page_path, &page.render()?)?;
                }
            }
            Ok(())
        }
        RecipeBuildOutput::Menu(t) => {
            let menu_relpath = Utf8PathBuf::from(format!("menu/{trimmed}.html"));
            let html = t.render()?;
            write_html(output, &menu_relpath, &html)
        }
    }
}
