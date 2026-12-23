//! L'application installable : le manifeste, le service worker (`sw.js`) et les balises
//! qui les relient à chaque page.

use std::path::Path;

use paquets::active::pwa::{Manifest, register_script, version};
use paquets::prelude::*;
use paquets::vitesse::Response;

use super::pages::OFFLINE;
use super::{is_static, link};

/// Le fond du site, clair et sombre (`--bg` de `style.css`) : la barre du navigateur.
const COLORS: [(&str, &str); 2] = [("light", "#f7f6fd"), ("dark", "#0b0b14")];
/// La couleur de l'application installée.
const THEME_COLOR: &str = "#0b0b14";

/// Le manifeste : nom, icônes, couleurs, captures et raccourcis (que le module `pwa`
/// d'Active ne connaît pas encore).
pub fn manifest() -> String {
    let base = Manifest::new("CineShuffle")
        .short_name("CineShuffle")
        .description("5 films et séries au hasard sur Netflix, Prime Video, Disney+ et HBO Max, vos votes et des suggestions selon vos goûts.")
        // L'adresse de départ servait d'identité avant : les applications déjà
        // installées restent les mêmes.
        .id(link("/"))
        .lang("fr")
        .start_url(link("/"))
        .scope(link("/"))
        .display("standalone")
        .orientation("portrait")
        .theme_color(THEME_COLOR)
        .background_color(THEME_COLOR)
        .categories(["entertainment", "lifestyle"])
        .icon(link("/icons/icon-192.png"), "192x192", "image/png")
        .icon(link("/icons/icon-512.png"), "512x512", "image/png")
        .maskable_icon(link("/icons/icon-maskable-512.png"), "512x512", "image/png")
        .to_json();
    let shot = |form: &str, sizes: &str, label: &str| {
        json!({
            "src": link(&format!("/screenshots/{form}.webp")),
            "sizes": sizes,
            "type": "image/webp",
            "form_factor": form,
            "label": label,
        })
    };
    let shortcut = |name: &str, path: &str| {
        json!({
            "name": name,
            "url": link(path),
            "icons": [{ "src": link("/icons/icon-192.png"), "sizes": "192x192", "type": "image/png" }],
        })
    };
    let mut manifest: paquets::serde_json::Value =
        paquets::serde_json::from_str(&base).unwrap_or_default();
    manifest["dir"] = json!("ltr");
    manifest["screenshots"] = json!([
        shot("narrow", "780x1688", "La sélection du jour, sur téléphone"),
        shot(
            "wide",
            "1280x800",
            "L'accueil de CineShuffle, sur ordinateur"
        ),
    ]);
    manifest["shortcuts"] = json!([
        shortcut("Sélection du jour", "/#selection"),
        shortcut("Mes suggestions", "/#gouts"),
        shortcut("Catalogue", "/catalogue/"),
    ]);
    manifest.to_string()
}

/// Les balises de chaque page : le manifeste, les couleurs, et l'inscription du service
/// worker (un script en ligne, que Paquets autorise par son empreinte dans la CSP).
pub fn head_tags() -> String {
    let mut tags = format!(
        r#"<link rel="manifest" href="{}"/>"#,
        link("/manifest.webmanifest")
    );
    for (scheme, color) in COLORS {
        tags.push_str(&format!(
            r#"<meta name="theme-color" media="(prefers-color-scheme: {scheme})" content="{color}"/>"#
        ));
    }
    tags.push_str(r#"<meta name="mobile-web-app-capable" content="yes"/>"#);
    tags.push_str(&format!(
        "<script>{}</script>",
        register_script(&link("/sw.js"))
    ));
    tags
}

/// Le service worker, avec la liste de ce qu'il garde dès la première visite. `version`
/// change avec le site : le nouveau cache remplace alors l'ancien.
pub fn worker(version: &str) -> String {
    let mut precache = vec![
        link("/"),
        link(OFFLINE),
        link("/manifest.webmanifest"),
        link("/favicon.svg"),
        link("/icons/icon-192.png"),
        link("/icons/apple-touch-icon.png"),
    ];
    for file in ["/pkg/cineshuffle.js", "/pkg/cineshuffle_bg.wasm"] {
        if Path::new(file.trim_start_matches('/')).is_file() {
            precache.push(link(file));
        }
    }
    if is_static() {
        // Les titres du tirage : sans eux, pas de sélection hors ligne.
        precache.push(link("/data/titres.json"));
    }
    include_str!("sw.js")
        .replace("__VERSION__", version)
        .replace("__BASE__", &json!(link("/")).to_string())
        .replace("__PRECACHE__", &json!(precache).to_string())
        .replace(
            "__NETWORK_ONLY__",
            &json!([link("/api/"), link("/health")]).to_string(),
        )
        .replace("__OFFLINE__", &json!(link(OFFLINE)).to_string())
}

/// La version du site servi par le serveur : ses styles, son manifeste, ses pages (elles
/// sont dans le programme, donc dans sa version) et les îlots.
fn server_version() -> String {
    let mut parts = vec![
        env!("CARGO_PKG_VERSION").as_bytes().to_vec(),
        manifest().into_bytes(),
        include_bytes!("style.css").to_vec(),
        include_bytes!("pages.rs").to_vec(),
    ];
    for file in ["pkg/cineshuffle.js", "pkg/cineshuffle_bg.wasm"] {
        parts.extend(std::fs::read(file));
    }
    version(&parts)
}

/// `/manifest.webmanifest` et `/sw.js`, à la racine : leur dossier est leur portée.
pub fn routes(app: &mut App) {
    let files = [
        (
            "/manifest.webmanifest",
            "application/manifest+json",
            manifest(),
        ),
        (
            "/sw.js",
            "text/javascript; charset=utf-8",
            worker(&server_version()),
        ),
    ];
    for (path, kind, body) in files {
        app.get(path, move |_| {
            let body = body.clone();
            async move {
                Response::new()
                    .header("content-type", kind)
                    .header("cache-control", "no-cache")
                    .send(body)
            }
        });
    }
}
