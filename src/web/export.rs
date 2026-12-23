//! `cineshuffle export <dossier>` : le site en fichiers statiques, pour GitHub Pages.
//!
//! Chaque page vient du serveur lui-même, par le client de test en mémoire de Paquets
//! (`app.test()`) : le site statique et le site hébergé sont identiques. Sans serveur,
//! les îlots gardent les votes et les titres proposés dans le navigateur.

use std::io;
use std::path::{Path, PathBuf};

use paquets::active::pwa::version;

use super::pages::{OFFLINE, PAGES, not_found_page};
use super::{app, pwa, set_static, source};

/// Le nombre de titres gardés par plateforme et par format dans l'instantané d'un site
/// statique (les plus connus, avec résumé et affiche).
const SNAPSHOT_SIZE: usize = 60;

/// Écrit le site dans `out`, liens derrière `base` (`""` ou `/CineShuffle`), adresses
/// absolues sur `site_url`. Renvoie le nombre de fichiers écrits.
pub async fn export(out: &Path, base: &str, site_url: Option<String>) -> io::Result<usize> {
    let base = base.trim_end_matches('/').to_owned();
    let site_url = site_url
        .or_else(|| (!base.is_empty()).then(|| format!("https://maxlestage.github.io{base}")));
    // Le serveur qu'appelle le site statique (CINESHUFFLE_API_URL, par exemple l'app Heroku) :
    // tout le catalogue. Sans lui, les îlots tirent dans l'instantané `data/titres.json`.
    let api = std::env::var("CINESHUFFLE_API_URL")
        .ok()
        .map(|u| u.trim().trim_end_matches('/').to_owned())
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"));
    // L'instantané d'abord : Wikidata est ensuite coupé pendant l'export.
    let pool = source::snapshot(SNAPSHOT_SIZE).await;
    println!("{} titres dans l'instantané", pool.len());
    source::set_pool(pool.clone());
    set_static(&base, site_url, api);
    if !Path::new("pkg").is_dir() {
        eprintln!("attention : pkg/ manque, les îlots ne seront pas interactifs (voir README.md)");
    }
    let out = std::path::absolute(out)?;
    let mut app = app();
    // Des fichiers statiques n'ont pas de serveur à protéger, et l'export demande toutes
    // les pages d'un coup (la limite de débit l'arrêterait).
    app.security(None);
    let client = app.test().await;

    let mut written = 0;
    // L'empreinte de tout ce qui est publié, qui nomme le cache du service worker.
    let mut fingerprint = Vec::new();
    let mut write = |path: &str, bytes: &[u8]| -> io::Result<()> {
        let file = out.join(path.trim_start_matches('/'));
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, bytes)?;
        fingerprint.push(version([path.as_bytes(), bytes]));
        written += 1;
        Ok(())
    };

    for page in PAGES.into_iter().chain([OFFLINE]) {
        let res = client.get(page).await;
        if res.status() != 200 {
            return Err(io::Error::other(format!("GET {page} : {}", res.status())));
        }
        write(
            &format!("{page}index.html"),
            with_base(&res.text(), &base).as_bytes(),
        )?;
    }
    let missing = not_found_page().await.render();
    write("404.html", with_base(&missing, &base).as_bytes())?;
    write(
        "/data/titres.json",
        paquets::serde_json::to_string(&pool)
            .map_err(io::Error::other)?
            .as_bytes(),
    )?;
    write("/manifest.webmanifest", pwa::manifest().as_bytes())?;
    for file in ["/sitemap.xml", "/robots.txt"] {
        let body = client.get(file).await.text();
        // Pas d'API sur un hébergement statique.
        write(file, body.replace("Disallow: /api/\n", "").as_bytes())?;
    }
    for folder in ["public", "pkg"] {
        let root = PathBuf::from(folder);
        let prefix = if folder == "pkg" { "pkg/" } else { "" };
        for file in files(&root) {
            let relative = file.strip_prefix(&root).map_err(io::Error::other)?;
            let url = format!("{prefix}{}", relative.to_string_lossy().replace('\\', "/"));
            // Les fichiers de wasm-bindgen inutiles au navigateur.
            if url.ends_with(".gitignore") || url.ends_with("package.json") {
                continue;
            }
            write(&url, &std::fs::read(&file)?)?;
        }
    }
    // Le catalogue, lisible sans serveur (par l'application iOS, par exemple).
    write("/api/titles.json", super::api::catalog_json().as_bytes())?;
    // Les fichiers sont servis tels quels : pas de Jekyll sur GitHub Pages.
    write(".nojekyll", b"")?;
    // Le service worker en dernier : son cache porte l'empreinte de tout le reste.
    std::fs::write(out.join("sw.js"), pwa::worker(&version(&fingerprint)))?;
    Ok(written + 1)
}

/// Les adresses que Paquets écrit lui-même (le chargeur des îlots) ne connaissent pas le
/// préfixe : elles le reçoivent ici. Les liens du site l'ont déjà.
pub fn with_base(html: &str, base: &str) -> String {
    html.replace("\"/pkg/", &format!("\"{base}/pkg/"))
}

/// Tous les fichiers sous `dir`.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found.sort();
    found
}
