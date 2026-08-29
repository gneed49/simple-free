use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::persistence;

#[component]
pub fn UpdatePanel() -> impl IntoView {
    let status = RwSignal::new(String::new());
    let available = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);

    if !persistence::is_desktop() {
        return ().into_any();
    }

    let check = move |_| {
        busy.set(true);
        status.set("Recherche d’une version signée…".into());
        spawn_local(async move {
            match persistence::invoke("check_for_update", &js_sys::Object::new()).await {
                Ok(value) if value.is_null() || value.is_undefined() => {
                    available.set(None);
                    status.set("Simple Free est à jour.".into());
                }
                Ok(value) => {
                    let version = value.as_string().unwrap_or_else(|| "nouvelle".into());
                    available.set(Some(version.clone()));
                    status.set(format!("La version {version} est disponible et sa signature sera vérifiée avant installation."));
                }
                Err(error) => status.set(error),
            }
            busy.set(false);
        });
    };

    let install = move |_| {
        busy.set(true);
        status.set("Téléchargement et vérification de la signature…".into());
        spawn_local(async move {
            if let Err(error) = persistence::invoke("install_update", &js_sys::Object::new()).await
            {
                status.set(error);
                busy.set(false);
            }
        });
    };

    view! {
        <section class="page update-settings-page">
            <div class="page-heading">
                <div><h1>"Mises à jour"</h1><p>"Canal GitHub officiel, manifeste et paquet vérifiés par signature."</p></div>
                <span class="local-first-badge">"Signé"</span>
            </div>
            <article class="settings-card update-card">
                <div><strong>"Simple Free 0.2.0"</strong><p>{move || status.get()}</p></div>
                <div class="heading-actions">
                    <button class="secondary-button" disabled=move || busy.get() on:click=check>"Rechercher"</button>
                    <Show when=move || available.get().is_some()>
                        <button class="primary-button" disabled=move || busy.get() on:click=install>"Installer et redémarrer"</button>
                    </Show>
                </div>
            </article>
        </section>
    }.into_any()
}
