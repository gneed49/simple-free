use leptos::{ev, prelude::*};
use simple_free_domain::{AppData, TaxMode};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use crate::persistence;

fn input(event: ev::Event) -> String {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|input| input.value())
        .unwrap_or_default()
}

fn select(event: ev::Event) -> String {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlSelectElement>().ok())
        .map(|select| select.value())
        .unwrap_or_default()
}

#[component]
pub fn Onboarding(
    data: RwSignal<AppData>,
    active: RwSignal<bool>,
    notice: RwSignal<Option<String>>,
) -> impl IntoView {
    let owner_name = RwSignal::new(String::new());
    let business_name = RwSignal::new(String::new());
    let legal_form = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let country = RwSignal::new("FR".to_string());
    let currency = RwSignal::new("EUR".to_string());
    let tax_mode = RwSignal::new(TaxMode::Exempt);

    view! {
        <div class="onboarding-backdrop">
            <section class="onboarding-card" role="dialog" aria-modal="true" aria-labelledby="onboarding-title">
                <div class="onboarding-intro">
                    <span class="onboarding-mark">"S"</span>
                    <small>"Simple Free V2"</small>
                    <h1 id="onboarding-title">"Créons un espace de travail propre"</h1>
                    <p>"Aucune donnée de démonstration ne sera ajoutée sans ton accord. Tes données restent locales et pourront être sauvegardées à tout moment."</p>
                    <ul>
                        <li>"Base SQLite locale et snapshots automatiques"</li>
                        <li>"Sauvegardes JSON restaurables"</li>
                        <li>"Fonctionnement hors ligne"</li>
                    </ul>
                </div>
                <form on:submit=move |event| {
                    event.prevent_default();
                    if owner_name.get().trim().is_empty() || business_name.get().trim().is_empty() {
                        notice.set(Some("Le nom du contact et la raison sociale sont obligatoires.".into()));
                        return;
                    }
                    let mut fresh = AppData::empty();
                    fresh.profile.owner_name = owner_name.get().trim().to_string();
                    fresh.profile.business_name = business_name.get().trim().to_string();
                    fresh.profile.legal_form = legal_form.get().trim().to_string();
                    fresh.profile.email = email.get().trim().to_string();
                    fresh.profile.address.country_code = country.get().trim().to_uppercase();
                    fresh.profile.currency = currency.get().trim().to_uppercase();
                    fresh.profile.tax_mode = tax_mode.get();
                    data.set(fresh);
                    active.set(false);
                    notice.set(Some("Espace V2 créé. Complète les mentions légales avant la première facture.".into()));
                }>
                    <div class="onboarding-form-heading">
                        <small>"Démarrage"</small>
                        <h2>"Ton entreprise"</h2>
                    </div>
                    <label>"Nom / contact"<input required autocomplete="name" prop:value=move || owner_name.get() on:input=move |event| owner_name.set(input(event))/></label>
                    <label>"Raison sociale"<input required autocomplete="organization" prop:value=move || business_name.get() on:input=move |event| business_name.set(input(event))/></label>
                    <div class="form-row">
                        <label>"Forme juridique"<input placeholder="Micro-entreprise, SASU, LLP…" prop:value=move || legal_form.get() on:input=move |event| legal_form.set(input(event))/></label>
                        <label>"Email"<input type="email" autocomplete="email" prop:value=move || email.get() on:input=move |event| email.set(input(event))/></label>
                    </div>
                    <div class="form-row">
                        <label>"Pays ISO"<input maxlength="2" prop:value=move || country.get() on:input=move |event| country.set(input(event))/></label>
                        <label>"Devise"<input maxlength="3" prop:value=move || currency.get() on:input=move |event| currency.set(input(event))/></label>
                    </div>
                    <label>"Régime de TVA"
                        <select on:change=move |event| tax_mode.set(if select(event) == "vat" { TaxMode::Vat } else { TaxMode::Exempt })>
                            <option value="exempt">"Franchise / exonération"</option>
                            <option value="vat">"Assujetti à la TVA"</option>
                        </select>
                    </label>
                    <button class="primary-button wide" type="submit">"Créer mon espace"</button>
                    <div class="onboarding-secondary-actions">
                        <button class="secondary-button" type="button" on:click=move |_| {
                            spawn_local(async move {
                                let passphrase = match persistence::prompt_backup_passphrase(
                                    "Phrase secrète de la sauvegarde (laisser vide uniquement pour un ancien JSON) :",
                                ) {
                                    Ok(Some(passphrase)) => passphrase,
                                    Ok(None) => String::new(),
                                    Err(error) => {
                                        notice.set(Some(error));
                                        return;
                                    }
                                };
                                match persistence::import_backup(&passphrase).await {
                                    Ok(Some(restored)) => {
                                        data.set(restored);
                                        active.set(false);
                                        notice.set(Some("Sauvegarde restaurée.".into()));
                                    }
                                    Ok(None) => {}
                                    Err(error) => notice.set(Some(error)),
                                }
                            });
                        }>"Restaurer une sauvegarde"</button>
                        <button class="text-button" type="button" on:click=move |_| {
                            data.set(AppData::demo());
                            active.set(false);
                            notice.set(Some("Mode démonstration chargé. Ces données sont fictives.".into()));
                        }>"Explorer la démonstration"</button>
                    </div>
                </form>
            </section>
        </div>
    }
}
