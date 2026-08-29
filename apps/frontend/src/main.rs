#![allow(clippy::collapsible_if, clippy::possible_missing_else)]

mod cloud;
mod cloud_ui;
mod onboarding;
mod persistence;
mod productivity;
mod updates_ui;

use std::collections::BTreeMap;

use chrono::{Datelike, Duration, Local, NaiveDate, Utc};
use gloo_storage::{LocalStorage, Storage};
use leptos::{ev, prelude::*};
use serde::Deserialize;
use simple_free_domain::export::{
    build_cra_csv, build_cra_pdf, build_invoice_pdf, build_report_rows,
};
use simple_free_domain::{
    ActivityEntry, AppData, BillingUnit, BusinessProfile, Client, CustomField, Invoice,
    InvoiceItem, InvoiceKind, InvoiceStatus, InvoiceTemplate, InvoiceUnit, PostalAddress, Rate,
    ReportGrouping, TaxMode, build_ubl_xml, electronic_readiness, format_money,
    validate_activity_entry,
};
use uuid::Uuid;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};

use cloud_ui::CloudAccount;
use onboarding::Onboarding;
use productivity::{ProjectsPage, QuotesPage};
use updates_ui::UpdatePanel;

const V2: &str = "simple-free:data:v2";
const V1: &str = "simple-free:data:v1";
const THEME: &str = "simple-free:dark:v1";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Activity,
    Projects,
    Quotes,
    Invoices,
    Clients,
    Settings,
}
impl Page {
    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Vue d’ensemble",
            Self::Activity => "Activité",
            Self::Projects => "Projets",
            Self::Quotes => "Devis",
            Self::Invoices => "Factures",
            Self::Clients => "Clients",
            Self::Settings => "Réglages",
        }
    }
}

#[derive(Deserialize)]
struct OldProfile {
    owner_name: String,
    business_name: String,
    email: String,
    address: String,
    registration_number: String,
    vat_number: String,
    iban: String,
    currency: String,
}
#[derive(Deserialize)]
struct OldClient {
    id: Uuid,
    name: String,
    company_name: String,
    billing_email: String,
    address: String,
    country: String,
    vat_number: String,
    currency: String,
    payment_terms_days: i32,
    invoice_reference: String,
    rates: Vec<Rate>,
    archived: bool,
}
#[derive(Deserialize)]
struct OldInvoice {
    id: Uuid,
    number: String,
    client_id: Uuid,
    issue_date: NaiveDate,
    due_date: NaiveDate,
    period_start: NaiveDate,
    period_end: NaiveDate,
    amount_cents: i64,
    currency: String,
    status: InvoiceStatus,
    paid_at: Option<NaiveDate>,
    source_activity_ids: Vec<Uuid>,
    note: String,
}
#[derive(Deserialize)]
struct OldData {
    profile: OldProfile,
    clients: Vec<OldClient>,
    activities: Vec<ActivityEntry>,
    invoices: Vec<OldInvoice>,
}

fn migrate(old: OldData) -> AppData {
    let mut data = AppData::empty();
    data.profile = BusinessProfile {
        owner_name: old.profile.owner_name,
        business_name: old.profile.business_name,
        email: old.profile.email,
        address: PostalAddress {
            line1: old.profile.address,
            country_code: "FR".into(),
            ..Default::default()
        },
        registration_number: old.profile.registration_number,
        vat_number: old.profile.vat_number,
        iban: old.profile.iban,
        currency: old.profile.currency,
        ..data.profile
    };
    data.clients = old
        .clients
        .into_iter()
        .map(|c| Client {
            id: c.id,
            name: c.name,
            company_name: c.company_name,
            billing_email: c.billing_email,
            address: PostalAddress {
                line1: c.address,
                country_code: if c.country.len() == 2 {
                    c.country.to_uppercase()
                } else {
                    "FR".into()
                },
                ..Default::default()
            },
            billing_address: None,
            delivery_address: None,
            siren: String::new(),
            vat_number: c.vat_number,
            currency: c.currency,
            payment_terms_days: c.payment_terms_days,
            invoice_reference: c.invoice_reference,
            rates: c.rates,
            custom_fields: vec![],
            archived: c.archived,
        })
        .collect();
    data.activities = old.activities;
    data.invoices = old
        .invoices
        .into_iter()
        .map(|i| Invoice {
            id: i.id,
            number: i.number,
            client_id: i.client_id,
            issuer: data.profile.party_snapshot(),
            customer: data
                .client(i.client_id)
                .map(Client::party_snapshot)
                .unwrap_or_default(),
            delivery_address: data
                .client(i.client_id)
                .and_then(|client| client.delivery_address.clone()),
            issue_date: i.issue_date,
            due_date: i.due_date,
            service_date: i.period_end,
            period_start: i.period_start,
            period_end: i.period_end,
            currency: i.currency,
            status: i.status,
            kind: InvoiceKind::Invoice,
            source_invoice_id: None,
            correction_reason: String::new(),
            paid_at: i.paid_at,
            template: data.profile.default_invoice_template,
            items: vec![InvoiceItem {
                id: Uuid::new_v4(),
                description: if i.note.is_empty() {
                    "Prestations".into()
                } else {
                    i.note.clone()
                },
                quantity: 1.0,
                unit: InvoiceUnit::Item,
                unit_price_cents: i.amount_cents,
                tax_rate_basis_points: 0,
                tax_exemption: data.profile.vat_exemption_text.clone(),
                source_activity_ids: i.source_activity_ids,
            }],
            purchase_order: String::new(),
            operation_category: "Prestation de services".into(),
            vat_on_debits: data.profile.vat_on_debits,
            note: i.note,
            custom_fields: vec![],
            terms: data.profile.legal_terms_snapshot(),
            locked_at: (i.status != InvoiceStatus::Draft).then(|| Utc::now().to_rfc3339()),
            updated_at: Utc::now().to_rfc3339(),
            revision_count: 0,
        })
        .collect();
    data
}

fn exists(key: &str) -> bool {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(key).ok().flatten())
        .is_some()
}
struct InitialLoad {
    data: AppData,
    notice: Option<String>,
    can_persist: bool,
    had_local_data: bool,
}

fn load() -> InitialLoad {
    if exists(V2) {
        return LocalStorage::get(V2)
            .map(|mut data: AppData| {
                data.normalize_v2();
                InitialLoad {
                data,
                notice: None,
                can_persist: true,
                had_local_data: true,
            }})
            .unwrap_or_else(|error| InitialLoad {
                data: AppData::empty(),
                notice: Some(format!("Données v2 illisibles ({error}). Elles sont conservées et la sauvegarde est suspendue.")),
                can_persist: false,
                had_local_data: true,
            });
    }
    if exists(V1) {
        return match LocalStorage::get::<OldData>(V1) {
            Ok(old) => {
                let data = migrate(old);
                match LocalStorage::set(V2, &data) {
                    Ok(()) => InitialLoad {
                        data,
                        notice: Some("Données locales migrées vers la version 2.".into()),
                        can_persist: true,
                        had_local_data: true,
                    },
                    Err(error) => InitialLoad {
                        data,
                        notice: Some(format!("Migration chargée mais non sauvegardée : {error}")),
                        can_persist: false,
                        had_local_data: true,
                    },
                }
            }
            Err(error) => InitialLoad {
                data: AppData::empty(),
                notice: Some(format!(
                    "Échec de migration v1 ({error}). Les anciennes données sont conservées."
                )),
                can_persist: false,
                had_local_data: true,
            },
        };
    }
    InitialLoad {
        data: AppData::empty(),
        notice: None,
        can_persist: true,
        had_local_data: false,
    }
}
fn input(e: ev::Event) -> String {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|i| i.value())
        .unwrap_or_default()
}
fn select(e: ev::Event) -> String {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok())
        .map(|i| i.value())
        .unwrap_or_default()
}
fn textarea(e: ev::Event) -> String {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
        .map(|i| i.value())
        .unwrap_or_default()
}
fn checked(e: ev::Event) -> bool {
    e.target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
        .is_some_and(|input| input.checked())
}
fn cents(s: &str) -> i64 {
    (s.trim()
        .replace(' ', "")
        .replace(',', ".")
        .parse::<f64>()
        .unwrap_or(0.0)
        * 100.0)
        .round() as i64
}
fn money_input(v: i64) -> String {
    format!("{:.2}", v as f64 / 100.0)
}

fn client_rate_for_unit(data: &AppData, client_id: Uuid, unit: BillingUnit) -> Option<i64> {
    data.client(client_id)
        .and_then(|client| {
            client
                .rates
                .iter()
                .find(|rate| rate.unit == unit && rate.is_default)
                .or_else(|| client.rates.iter().find(|rate| rate.unit == unit))
        })
        .map(|rate| rate.amount_cents)
}

fn activity_can_be_imported(
    entry: &ActivityEntry,
    client_id: Uuid,
    invoice_id: Option<Uuid>,
    imported_ids: &[Uuid],
) -> bool {
    entry.client_id == client_id
        && (entry.invoice_id.is_none() || entry.invoice_id == invoice_id)
        && !imported_ids.contains(&entry.id)
}

fn shift_month(month: NaiveDate, delta: i32) -> NaiveDate {
    let absolute = month.year() * 12 + month.month0() as i32 + delta;
    NaiveDate::from_ymd_opt(
        absolute.div_euclid(12),
        absolute.rem_euclid(12) as u32 + 1,
        1,
    )
    .expect("valid shifted month")
}

fn short_month(month: u32) -> &'static str {
    match month {
        1 => "Jan.",
        2 => "Fév.",
        3 => "Mars",
        4 => "Avr.",
        5 => "Mai",
        6 => "Juin",
        7 => "Juil.",
        8 => "Août",
        9 => "Sept.",
        10 => "Oct.",
        11 => "Nov.",
        _ => "Déc.",
    }
}

fn js_error(value: JsValue) -> String {
    value
        .as_string()
        .unwrap_or_else(|| "Le téléchargement natif a échoué.".into())
}

async fn download(name: String, mime: &'static str, bytes: Vec<u8>) -> Result<(), String> {
    if let Some(window) = web_sys::window() {
        if let Ok(internals) = js_sys::Reflect::get(&window, &"__TAURI_INTERNALS__".into()) {
            if !internals.is_undefined() {
                let invoke = js_sys::Reflect::get(&internals, &"invoke".into())
                    .ok()
                    .and_then(|value| value.dyn_into::<js_sys::Function>().ok());
                if let Some(invoke) = invoke {
                    let args = js_sys::Object::new();
                    let byte_values = js_sys::Array::new();
                    for byte in &bytes {
                        byte_values.push(&(*byte as u32).into());
                    }
                    js_sys::Reflect::set(&args, &"filename".into(), &name.clone().into()).ok();
                    js_sys::Reflect::set(&args, &"bytes".into(), &byte_values).ok();
                    let response = invoke
                        .call2(&internals, &"save_export".into(), &args)
                        .map_err(|_| {
                            "Le dialogue de sauvegarde Tauri n’a pas pu être ouvert".to_string()
                        })?;
                    JsFuture::from(js_sys::Promise::resolve(&response))
                        .await
                        .map_err(js_error)?;
                    return Ok(());
                }
            }
        }
    }
    let array = js_sys::Uint8Array::from(bytes.as_slice());
    let parts = js_sys::Array::new();
    parts.push(&array.buffer());
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts)
        .map_err(|_| "Création du fichier impossible".to_string())?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|_| "Téléchargement impossible".to_string())?;
    let a = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("Document indisponible")?
        .create_element("a")
        .map_err(|_| "Lien indisponible")?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "Lien invalide")?;
    a.set_href(&url);
    a.set_download(&name);
    a.click();
    web_sys::Url::revoke_object_url(&url).ok();
    Ok(())
}
fn open_invoice(id: Uuid, selected: RwSignal<Option<Uuid>>, page: RwSignal<Page>) {
    selected.set(Some(id));
    page.set(Page::Invoices)
}

#[component]
fn GlobalSearch(
    data: RwSignal<AppData>,
    page: RwSignal<Page>,
    selected: RwSignal<Option<Uuid>>,
    client_editor: RwSignal<Option<Option<Uuid>>>,
    query: RwSignal<String>,
) -> impl IntoView {
    view! {
        <Show when=move || { query.get().trim().chars().count() >= 2 }>
            <button class="search-scrim" aria-label="Fermer la recherche" on:click=move |_| query.set(String::new())></button>
            <section class="search-palette" role="dialog" aria-label="Résultats de recherche">
                <div class="search-palette-head"><strong>{move || format!("Résultats pour « {} »", query.get().trim())}</strong><button class="icon-button mini" on:click=move |_| query.set(String::new())>"×"</button></div>
                {move || {
                    let needle = query.get().trim().to_lowercase();
                    let snapshot = data.get();
                    let invoice_hits = snapshot.invoices.iter().filter(|invoice| {
                        invoice.number.to_lowercase().contains(&needle)
                            || invoice.customer.legal_name.to_lowercase().contains(&needle)
                            || invoice.note.to_lowercase().contains(&needle)
                    }).take(6).cloned().collect::<Vec<_>>();
                    let client_hits = snapshot.clients.iter().filter(|client| {
                        client.company_name.to_lowercase().contains(&needle)
                            || client.name.to_lowercase().contains(&needle)
                            || client.billing_email.to_lowercase().contains(&needle)
                    }).take(6).cloned().collect::<Vec<_>>();
                    let project_hits = snapshot.projects.iter().filter(|project| {
                        project.name.to_lowercase().contains(&needle)
                            || project.code.to_lowercase().contains(&needle)
                            || project.notes.to_lowercase().contains(&needle)
                    }).take(6).cloned().collect::<Vec<_>>();
                    let quote_hits = snapshot.quotes.iter().filter(|quote| {
                        quote.number.to_lowercase().contains(&needle)
                            || quote.note.to_lowercase().contains(&needle)
                            || quote.items.iter().any(|item| item.description.to_lowercase().contains(&needle))
                    }).take(6).cloned().collect::<Vec<_>>();
                    let has_invoice_hits = !invoice_hits.is_empty();
                    let has_client_hits = !client_hits.is_empty();
                    let has_project_hits = !project_hits.is_empty();
                    let has_quote_hits = !quote_hits.is_empty();
                    let empty = invoice_hits.is_empty() && client_hits.is_empty() && project_hits.is_empty() && quote_hits.is_empty();
                    view! {
                        <div class="search-results">
                            <Show when=move || has_invoice_hits><div class="search-group"><small>"Factures"</small>{invoice_hits.clone().into_iter().map(|invoice| { let id=invoice.id; view! { <button on:click=move |_| { selected.set(Some(id)); page.set(Page::Invoices); query.set(String::new()); }><span>"▤"</span><div><strong>{invoice.number}</strong><small>{invoice.customer.legal_name}</small></div><em>{invoice.status.label()}</em></button> } }).collect_view()}</div></Show>
                            <Show when=move || has_client_hits><div class="search-group"><small>"Clients"</small>{client_hits.clone().into_iter().map(|client| { let id=client.id; view! { <button on:click=move |_| { client_editor.set(Some(Some(id))); page.set(Page::Clients); query.set(String::new()); }><span>"♙"</span><div><strong>{client.company_name}</strong><small>{client.billing_email}</small></div></button> } }).collect_view()}</div></Show>
                            <Show when=move || has_project_hits><div class="search-group"><small>"Projets"</small>{project_hits.clone().into_iter().map(|project| view! { <button on:click=move |_| { page.set(Page::Projects); query.set(String::new()); }><span>"◉"</span><div><strong>{project.name}</strong><small>{project.code}</small></div><em>{project.status.label()}</em></button> }).collect_view()}</div></Show>
                            <Show when=move || has_quote_hits><div class="search-group"><small>"Devis"</small>{quote_hits.clone().into_iter().map(|quote| view! { <button on:click=move |_| { page.set(Page::Quotes); query.set(String::new()); }><span>"◇"</span><div><strong>{quote.number}</strong><small>{quote.items.first().map(|item| item.description.clone()).unwrap_or_default()}</small></div><em>{quote.status.label()}</em></button> }).collect_view()}</div></Show>
                            <Show when=move || empty><div class="empty-state compact-empty">"Aucun client, projet, devis ou document ne correspond."</div></Show>
                        </div>
                    }
                }}
            </section>
        </Show>
    }
}

fn main() {
    leptos::mount::mount_to_body(App)
}

#[component]
fn App() -> impl IntoView {
    let initial = load();
    let desktop = persistence::is_desktop();
    let initial_data = initial.data.clone();
    let data = RwSignal::new(initial.data);
    let page = RwSignal::new(Page::Overview);
    let selected = RwSignal::new(None::<Uuid>);
    let client_editor = RwSignal::new(None::<Option<Uuid>>);
    let invoice_editor = RwSignal::new(None::<Option<Uuid>>);
    let notice = RwSignal::new(initial.notice);
    let ready = RwSignal::new(!desktop);
    let can_persist = RwSignal::new(initial.can_persist);
    let onboarding = RwSignal::new(!initial.had_local_data);
    let storage_label = RwSignal::new(if desktop {
        "Chargement SQLite…".to_string()
    } else {
        "Stockage navigateur".to_string()
    });
    let dark = RwSignal::new(LocalStorage::get(THEME).unwrap_or(false));
    let search_query = RwSignal::new(String::new());

    if desktop {
        let had_local_data = initial.had_local_data;
        spawn_local(async move {
            match persistence::load_desktop().await {
                Ok(Some(stored)) => {
                    data.set(stored);
                    onboarding.set(false);
                    storage_label.set("SQLite local".into());
                }
                Ok(None) if had_local_data && initial.can_persist => {
                    match persistence::save(&initial_data).await {
                        Ok(()) => {
                            data.set(initial_data);
                            onboarding.set(false);
                            storage_label.set("SQLite local · migration terminée".into());
                            notice.set(Some(
                                "Données WebView copiées dans la base SQLite V2. La source précédente est conservée."
                                    .into(),
                            ));
                        }
                        Err(error) => {
                            can_persist.set(false);
                            notice.set(Some(error));
                        }
                    }
                }
                Ok(None) => {
                    onboarding.set(true);
                    storage_label.set("SQLite local · nouvel espace".into());
                }
                Err(error) => {
                    can_persist.set(false);
                    notice.set(Some(error));
                }
            }
            ready.set(true);
        });
    }

    Effect::new(move |_| {
        let snapshot = data.get();
        if ready.get() && can_persist.get() && !onboarding.get() {
            spawn_local(async move {
                if let Err(error) = persistence::save(&snapshot).await {
                    can_persist.set(false);
                    notice.set(Some(error));
                }
            });
        }
    });
    Effect::new(move |_| {
        let _ = LocalStorage::set(THEME, dark.get());
    });
    view! {
        <div class="app-root" class:dark=move || dark.get()>
            <aside class="sidebar">
                <div class="brand"><span>"S"</span><strong>"Simple Free"</strong></div>
                <nav>
                    {[(Page::Overview,"⌂"),(Page::Activity,"◫"),(Page::Projects,"◉"),(Page::Quotes,"◇"),(Page::Invoices,"▤"),(Page::Clients,"♙")]
                        .into_iter()
                        .map(|(item, icon)| view! {
                            <button class:active=move || page.get() == item on:click=move |_| page.set(item)>
                                <span>{icon}</span><span>{item.label()}</span>
                            </button>
                        })
                        .collect_view()}
                </nav>
                <div class="sidebar-bottom">
                    <button class:active=move || page.get() == Page::Settings on:click=move |_| page.set(Page::Settings)>"⚙ Réglages"</button>
                    <button class="profile-row" aria-label="Changer de thème" on:click=move |_| dark.update(|value| *value = !*value)>
                        <span class="avatar">"SF"</span>
                        <span class="profile-copy"><strong>{move || data.get().profile.owner_name}</strong><small>{move || storage_label.get()}</small></span>
                    </button>
                </div>
            </aside>
            <main class="app-main">
                <header class="topbar">
                    <span class="breadcrumb">{move || page.get().label()}</span>
                    <label class="global-search"><span>"⌕"</span><input aria-label="Rechercher partout" placeholder="Rechercher client, projet, devis, facture…" prop:value=move || search_query.get() on:input=move |event| search_query.set(input(event))/></label>
                    <span class="sync-state" class:error=move || !can_persist.get()><i></i>{move || if can_persist.get() { storage_label.get() } else { "Sauvegarde suspendue".into() }}</span>
                </header>
                <GlobalSearch data=data page=page selected=selected client_editor=client_editor query=search_query/>
                <Show when=move || notice.get().is_some()>
                    <div class="notice-banner"><span>{move || notice.get().unwrap_or_default()}</span><button on:click=move |_| notice.set(None)>"×"</button></div>
                </Show>
                <Show when=move || ready.get() fallback=move || view! { <div class="app-loading"><span class="onboarding-mark">"S"</span><p>"Ouverture de la base locale…"</p></div> }>
                    {move || match page.get() {
                        Page::Overview => view! { <Overview data=data page=page selected=selected/> }.into_any(),
                        Page::Activity => view! { <Activity data=data notice=notice/> }.into_any(),
                        Page::Projects => view! { <ProjectsPage data=data notice=notice/> }.into_any(),
                        Page::Quotes => view! { <QuotesPage data=data notice=notice/> }.into_any(),
                        Page::Invoices => view! { <Invoices data=data selected=selected editing=invoice_editor notice=notice/> }.into_any(),
                        Page::Clients => view! { <Clients data=data editing=client_editor notice=notice/> }.into_any(),
                        Page::Settings => view! { <Settings data=data onboarding=onboarding notice=notice/> }.into_any(),
                    }}
                </Show>
            </main>
            {move || client_editor.get().map(|id| view! { <ClientModal data=data editing=client_editor id=id notice=notice/> })}
            {move || invoice_editor.get().map(|id| view! { <InvoiceModal data=data editing=invoice_editor selected=selected id=id notice=notice/> })}
            <Show when=move || ready.get() && onboarding.get()>
                <Onboarding data=data active=onboarding notice=notice/>
            </Show>
        </div>
    }
}

#[component]
fn Overview(
    data: RwSignal<AppData>,
    page: RwSignal<Page>,
    selected: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let today = Local::now().date_naive();
    let current_month =
        NaiveDate::from_ymd_opt(today.year(), today.month(), 1).expect("valid current month");
    let period = RwSignal::new(6_i32);

    view! {
        <section class="page">
            <div class="page-heading">
                <div>
                    <h1>{move || format!("Bonjour {}", data.get().profile.owner_name)}</h1>
                    <p>"Ton activité, sans mélanger unités ni devises."</p>
                </div>
                <button class="primary-button" on:click=move |_| page.set(Page::Activity)>
                    "+ Ajouter une activité"
                </button>
            </div>

            <div class="overview-toolbar">
                <span>"Période affichée"</span>
                <div class="segmented">
                    {[1, 3, 6, 12]
                        .into_iter()
                        .map(|months| {
                            view! {
                                <button
                                    class:active=move || period.get() == months
                                    on:click=move |_| period.set(months)
                                >
                                    {format!("{months} mois")}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </div>

            <div class="metrics-strip activity-metrics">
                <div class="metric">
                    <div>
                        <small>"Jours travaillés"</small>
                        <strong>{move || {
                            let start = shift_month(current_month, 1 - period.get());
                            let (_, end) = AppData::month_bounds(today.year(), today.month());
                            format!(
                                "{:.1} j",
                                data.get().activity_totals_for_range(start, end).worked_days
                            )
                        }}</strong>
                    </div>
                </div>
                <div class="metric">
                    <div>
                        <small>"Heures travaillées"</small>
                        <strong>{move || {
                            let start = shift_month(current_month, 1 - period.get());
                            let (_, end) = AppData::month_bounds(today.year(), today.month());
                            format!(
                                "{:.1} h",
                                data.get().activity_totals_for_range(start, end).worked_hours
                            )
                        }}</strong>
                    </div>
                </div>
                <div class="metric currency-metric">
                    <div>
                        <small>"À facturer"</small>
                        {move || {
                            let start = shift_month(current_month, 1 - period.get());
                            let (_, end) = AppData::month_bounds(today.year(), today.month());
                            data.get()
                                .money_totals_for_range(start, end)
                                .into_iter()
                                .map(|(currency, totals)| {
                                    view! {
                                        <strong>{format_money(totals.to_invoice_cents, &currency)}</strong>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>
                </div>
                <div class="metric currency-metric">
                    <div>
                        <small>"À encaisser"</small>
                        {move || {
                            let start = shift_month(current_month, 1 - period.get());
                            let (_, end) = AppData::month_bounds(today.year(), today.month());
                            data.get()
                                .money_totals_for_range(start, end)
                                .into_iter()
                                .map(|(currency, totals)| {
                                    view! {
                                        <strong>{format_money(totals.to_collect_cents, &currency)}</strong>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>
                </div>
            </div>

            <div class="chart-grid">
                <article class="chart-card">
                    <div class="section-heading">
                        <div>
                            <small>"Chiffre d’affaires facturé"</small>
                            <h2>{move || data.get().profile.currency}</h2>
                        </div>
                    </div>
                    <div class="bar-chart">
                        {move || {
                            let snapshot = data.get();
                            let currency = snapshot.profile.currency.clone();
                            let points = (1 - period.get()..=0)
                                .map(|offset| {
                                    let month = shift_month(current_month, offset);
                                    let total = snapshot
                                        .invoices
                                        .iter()
                                        .filter(|invoice| {
                                            invoice.currency == currency
                                                && invoice.status != InvoiceStatus::Cancelled
                                                && invoice.issue_date.year() == month.year()
                                                && invoice.issue_date.month() == month.month()
                                        })
                                        .map(Invoice::total_cents)
                                        .sum::<i64>();
                                    (month, total)
                                })
                                .collect::<Vec<_>>();
                            let max = points.iter().map(|(_, value)| *value).max().unwrap_or(0).max(1);
                            points
                                .into_iter()
                                .map(|(month, value)| {
                                    let height = ((value as f64 / max as f64) * 100.0).max(if value > 0 { 4.0 } else { 0.0 });
                                    view! {
                                        <div class="bar-column" title=format_money(value, &currency)>
                                            <div class="bar-value" style=format!("height:{height:.1}%")></div>
                                            <small>{short_month(month.month())}</small>
                                        </div>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>
                </article>

                <article class="chart-card">
                    <div class="section-heading">
                        <div>
                            <small>"Activité"</small>
                            <h2>"Jours travaillés"</h2>
                        </div>
                    </div>
                    <div class="bar-chart activity-chart">
                        {move || {
                            let snapshot = data.get();
                            let points = (1 - period.get()..=0)
                                .map(|offset| {
                                    let month = shift_month(current_month, offset);
                                    let (start, end) = AppData::month_bounds(month.year(), month.month());
                                    let total = snapshot.activity_totals_for_range(start, end).worked_days;
                                    (month, total)
                                })
                                .collect::<Vec<_>>();
                            let max = points
                                .iter()
                                .map(|(_, value)| *value)
                                .fold(0.0_f64, f64::max)
                                .max(1.0);
                            points
                                .into_iter()
                                .map(|(month, value)| {
                                    let height = ((value / max) * 100.0).max(if value > 0.0 { 4.0 } else { 0.0 });
                                    view! {
                                        <div class="bar-column" title=format!("{value:.1} j")>
                                            <div class="bar-value" style=format!("height:{height:.1}%")></div>
                                            <small>{short_month(month.month())}</small>
                                        </div>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>
                </article>
            </div>

            <section class="invoice-section">
                <div class="section-heading">
                    <h2>"Dernières factures"</h2>
                    <button class="text-button" on:click=move |_| page.set(Page::Invoices)>
                        "Voir toutes →"
                    </button>
                </div>
                <InvoiceTable data=data selected=selected page=page limit=5/>
            </section>
        </section>
    }
}

#[component]
fn InvoiceTable(
    data: RwSignal<AppData>,
    selected: RwSignal<Option<Uuid>>,
    page: RwSignal<Page>,
    limit: usize,
) -> impl IntoView {
    view! {<div class="table-shell"><table class="data-table"><thead><tr><th>"Numéro"</th><th>"Client"</th><th>"Émission"</th><th>"Statut"</th><th>"TTC"</th></tr></thead><tbody>{move||{let s=data.get();s.invoices.iter().take(limit).cloned().map(|i|{let id=i.id;let client=s.client(i.client_id).map(|c|c.company_name.clone()).unwrap_or_else(||i.customer.legal_name.clone());view!{<tr class="clickable-row" on:click=move |_|open_invoice(id,selected,page)><td><strong>{i.number.clone()}</strong></td><td>{client}</td><td>{i.issue_date.format("%d/%m/%Y").to_string()}</td><td><span class=format!("status {}",i.status.css_class())>{i.status.label()}</span></td><td>{format_money(i.total_cents(),&i.currency)}</td></tr>}}).collect_view()}}</tbody></table></div>}
}

#[component]
fn Activity(data: RwSignal<AppData>, notice: RwSignal<Option<String>>) -> impl IntoView {
    let today = Local::now().date_naive();
    let month = RwSignal::new(
        NaiveDate::from_ymd_opt(today.year(), today.month(), 1).expect("valid current month"),
    );
    let grouping = RwSignal::new(ReportGrouping::Daily);
    let add = RwSignal::new(None::<NaiveDate>);
    let shift = move |delta: i32| month.set(shift_month(month.get(), delta));

    view! {
        <section class="page">
            <div class="page-heading">
                <div>
                    <h1>"Activité & CRA"</h1>
                    <p>"Jours plafonnés à 1 ; heures par pas de 0,5, dans la limite de 24 h."</p>
                </div>
                <button class="primary-button" on:click=move |_| add.set(Some(today))>
                    "+ Ajouter"
                </button>
            </div>

            <div class="activity-layout">
                <section class="calendar-panel">
                    <div class="calendar-toolbar">
                        <button class="icon-button" on:click=move |_| shift(-1)>"‹"</button>
                        <h2>{move || month.get().format("%m/%Y").to_string()}</h2>
                        <button class="icon-button" on:click=move |_| shift(1)>"›"</button>
                    </div>
                    <div class="calendar-grid simple-calendar">
                        {move || {
                            let m = month.get();
                            let (_, end) = AppData::month_bounds(m.year(), m.month());
                            (1..=end.day())
                                .map(|day| {
                                    let date = NaiveDate::from_ymd_opt(m.year(), m.month(), day)
                                        .expect("valid calendar day");
                                    let entries = data
                                        .get()
                                        .activities
                                        .into_iter()
                                        .filter(|entry| entry.date == date)
                                        .collect::<Vec<_>>();
                                    let days = entries
                                        .iter()
                                        .filter(|entry| entry.unit == BillingUnit::Day)
                                        .map(|entry| entry.quantity)
                                        .sum::<f64>();
                                    let hours = entries
                                        .iter()
                                        .filter(|entry| entry.unit == BillingUnit::Hour)
                                        .map(|entry| entry.quantity)
                                        .sum::<f64>();
                                    let has_days = days > 0.0;
                                    let has_hours = hours > 0.0;
                                    view! {
                                        <button
                                            class="day-cell"
                                            class:today=date == today
                                            on:click=move |_| add.set(Some(date))
                                        >
                                            <span class="day-number">{day}</span>
                                            <Show when=move || has_days>
                                                <span class="day-activity">{format!("{days:.1} j")}</span>
                                            </Show>
                                            <Show when=move || has_hours>
                                                <small>{format!("{hours:.1} h")}</small>
                                            </Show>
                                        </button>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>
                </section>
                <aside class="month-summary">
                    <small>"Totaux séparés"</small>
                    <dl>
                        <div>
                            <dt>"Jours"</dt>
                            <dd>{move || {
                                let m = month.get();
                                let (start, end) = AppData::month_bounds(m.year(), m.month());
                                format!(
                                    "{:.1}",
                                    data.get().activity_totals_for_range(start, end).worked_days
                                )
                            }}</dd>
                        </div>
                        <div>
                            <dt>"Heures"</dt>
                            <dd>{move || {
                                let m = month.get();
                                let (start, end) = AppData::month_bounds(m.year(), m.month());
                                format!(
                                    "{:.1}",
                                    data.get().activity_totals_for_range(start, end).worked_hours
                                )
                            }}</dd>
                        </div>
                    </dl>
                </aside>
            </div>

            <section class="cra-panel">
                <div class="section-heading">
                    <div>
                        <h2>"Aperçu du CRA"</h2>
                        <div class="segmented">
                            {[ReportGrouping::Daily, ReportGrouping::Weekly]
                                .into_iter()
                                .map(|value| {
                                    view! {
                                        <button
                                            class:active=move || grouping.get() == value
                                            on:click=move |_| grouping.set(value)
                                        >
                                            {value.label()}
                                        </button>
                                    }
                                })
                                .collect_view()}
                        </div>
                    </div>
                    <div class="heading-actions">
                        <button
                            class="secondary-button"
                            on:click=move |_| {
                                let m = month.get();
                                let group = grouping.get();
                                let bytes = build_cra_csv(&data.get(), m.year(), m.month(), group);
                                let filename = format!(
                                    "cra-{}-{:02}-{}.csv",
                                    m.year(),
                                    m.month(),
                                    group.filename_label()
                                );
                                spawn_local(async move {
                                    let message = match download(
                                        filename,
                                        "text/csv;charset=utf-8",
                                        bytes,
                                    )
                                    .await
                                    {
                                        Ok(()) => "CSV téléchargé.".into(),
                                        Err(error) => error,
                                    };
                                    notice.set(Some(message));
                                });
                            }
                        >
                            "Télécharger le CSV"
                        </button>
                        <button
                            class="primary-button"
                            on:click=move |_| {
                                let m = month.get();
                                let group = grouping.get();
                                let bytes = build_cra_pdf(&data.get(), m.year(), m.month(), group);
                                let filename = format!(
                                    "cra-{}-{:02}-{}.pdf",
                                    m.year(),
                                    m.month(),
                                    group.filename_label()
                                );
                                spawn_local(async move {
                                    let message = match download(filename, "application/pdf", bytes).await {
                                        Ok(()) => "PDF téléchargé.".into(),
                                        Err(error) => error,
                                    };
                                    notice.set(Some(message));
                                });
                            }
                        >
                            "Télécharger le PDF"
                        </button>
                    </div>
                </div>
                <div class="table-shell">
                    <table class="data-table">
                        <thead>
                            <tr>
                                <th>"Période"</th>
                                <th>"Client"</th>
                                <th>"Description"</th>
                                <th>"Quantité"</th>
                                <th>"Tarif"</th>
                                <th>"Montant"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || {
                                let m = month.get();
                                build_report_rows(&data.get(), m.year(), m.month(), grouping.get())
                                    .into_iter()
                                    .map(|row| {
                                        let currency = row.currency.clone();
                                        view! {
                                            <tr>
                                                <td>{row.period}</td>
                                                <td>{row.client}</td>
                                                <td>{row.description}</td>
                                                <td>{format!(
                                                    "{:.1} {}",
                                                    row.quantity,
                                                    row.unit.short_label()
                                                )}</td>
                                                <td>{format_money(row.rate_cents, &currency)}</td>
                                                <td>{format_money(row.amount_cents, &currency)}</td>
                                            </tr>
                                        }
                                    })
                                    .collect_view()
                            }}
                        </tbody>
                    </table>
                </div>
            </section>
        </section>
        {move || {
            add.get().map(|date| {
                view! { <ActivityModal data=data date=date open=add notice=notice/> }
            })
        }}
    }
}

#[component]
fn ActivityModal(
    data: RwSignal<AppData>,
    date: NaiveDate,
    open: RwSignal<Option<NaiveDate>>,
    notice: RwSignal<Option<String>>,
) -> impl IntoView {
    let snapshot = data.get_untracked();
    let referenced_clients = snapshot
        .activities
        .iter()
        .filter(|entry| entry.date == date)
        .map(|entry| entry.client_id)
        .collect::<Vec<_>>();
    let clients = snapshot
        .clients
        .iter()
        .filter(|candidate| !candidate.archived || referenced_clients.contains(&candidate.id))
        .cloned()
        .collect::<Vec<_>>();
    let first = clients
        .iter()
        .find(|candidate| !candidate.archived)
        .cloned();
    let editing_id = RwSignal::new(None::<Uuid>);
    let client = RwSignal::new(first.as_ref().map(|value| value.id).unwrap_or(Uuid::nil()));
    let initial_rate = first.as_ref().and_then(Client::default_rate).cloned();
    let unit = RwSignal::new(
        initial_rate
            .as_ref()
            .map(|value| value.unit)
            .unwrap_or(BillingUnit::Day),
    );
    let quantity = RwSignal::new(1.0);
    let rate = RwSignal::new(
        initial_rate
            .as_ref()
            .map(|value| value.amount_cents)
            .unwrap_or(0),
    );
    let note = RwSignal::new(String::new());
    let pending_delete = RwSignal::new(None::<Uuid>);

    let reset_form = move || {
        let current = data.get_untracked();
        let fallback = current.clients.iter().find(|candidate| !candidate.archived);
        let fallback_rate = fallback.and_then(Client::default_rate);
        editing_id.set(None);
        client.set(fallback.map(|value| value.id).unwrap_or(Uuid::nil()));
        unit.set(
            fallback_rate
                .map(|value| value.unit)
                .unwrap_or(BillingUnit::Day),
        );
        quantity.set(
            if fallback_rate.is_some_and(|value| value.unit == BillingUnit::Hour) {
                0.5
            } else {
                1.0
            },
        );
        rate.set(fallback_rate.map(|value| value.amount_cents).unwrap_or(0));
        note.set(String::new());
    };
    let load_entry = move |id: Uuid| {
        let Some(entry) = data
            .get_untracked()
            .activities
            .into_iter()
            .find(|entry| entry.id == id && entry.date == date)
        else {
            return;
        };
        if entry.invoice_id.is_some() {
            notice.set(Some(
                "Cette activité est déjà facturée et ne peut plus être modifiée ici.".into(),
            ));
            return;
        }
        editing_id.set(Some(entry.id));
        client.set(entry.client_id);
        unit.set(entry.unit);
        quantity.set(entry.quantity);
        rate.set(entry.rate_cents);
        note.set(entry.note);
    };

    view! {
        <>
            <button class="scrim" on:click=move |_| open.set(None)></button>
            <aside class="drawer activity-drawer">
                <div class="drawer-header">
                    <div>
                        <small>"Activités du jour"</small>
                        <h2>{date.format("%d/%m/%Y").to_string()}</h2>
                    </div>
                    <button class="icon-button" on:click=move |_| open.set(None)>"×"</button>
                </div>

                <div class="activity-day-summary">
                    <div>
                        <small>"Journées"</small>
                        <strong>{move || {
                            let total = data
                                .get()
                                .activities
                                .iter()
                                .filter(|entry| entry.date == date && entry.unit == BillingUnit::Day)
                                .map(|entry| entry.quantity)
                                .sum::<f64>();
                            let total = if total.abs() < 0.001 { 0.0 } else { total };
                            format!("{total:.1} / 1 j")
                        }}</strong>
                    </div>
                    <div>
                        <small>"Heures"</small>
                        <strong>{move || {
                            let total = data
                                .get()
                                .activities
                                .iter()
                                .filter(|entry| entry.date == date && entry.unit == BillingUnit::Hour)
                                .map(|entry| entry.quantity)
                                .sum::<f64>();
                            let total = if total.abs() < 0.001 { 0.0 } else { total };
                            format!("{total:.1} / 24 h")
                        }}</strong>
                    </div>
                    <button class="secondary-button compact" type="button" on:click=move |_| reset_form()>
                        "+ Ajouter"
                    </button>
                </div>

                <div class="activity-list">
                    {move || {
                        let snapshot = data.get();
                        let mut entries = snapshot
                            .activities
                            .iter()
                            .filter(|entry| entry.date == date)
                            .cloned()
                            .collect::<Vec<_>>();
                        entries.sort_by(|left, right| {
                            left.client_id
                                .cmp(&right.client_id)
                                .then_with(|| left.id.cmp(&right.id))
                        });
                        if entries.is_empty() {
                            return view! {
                                <p class="empty-state">"Aucune activité enregistrée pour cette date."</p>
                            }
                            .into_any();
                        }
                        entries
                            .into_iter()
                            .map(|entry| {
                                let id = entry.id;
                                let locked = entry.invoice_id.is_some();
                                let client_name = snapshot
                                    .client(entry.client_id)
                                    .map(|value| value.company_name.clone())
                                    .unwrap_or_else(|| "Client supprimé".into());
                                let amount = (entry.quantity * entry.rate_cents as f64).round() as i64;
                                view! {
                                    <article
                                        class="activity-entry"
                                        class:active=move || editing_id.get() == Some(id)
                                        class:locked=locked
                                        on:click=move |_| load_entry(id)
                                    >
                                        <div class="activity-entry-main">
                                            <div>
                                                <strong>{client_name}</strong>
                                                <p>{if entry.note.trim().is_empty() {
                                                    "Prestation".into()
                                                } else {
                                                    entry.note.clone()
                                                }}</p>
                                            </div>
                                            <div class="activity-entry-value">
                                                <strong>{format!(
                                                    "{:.1} {}",
                                                    entry.quantity,
                                                    entry.unit.short_label()
                                                )}</strong>
                                                <small>{format_money(amount, &entry.currency)}</small>
                                            </div>
                                        </div>
                                        <div class="activity-entry-actions">
                                            <Show
                                                when=move || locked
                                                fallback=move || {
                                                    view! {
                                                        <button
                                                            class="text-button"
                                                            type="button"
                                                            on:click=move |event| {
                                                                event.stop_propagation();
                                                                load_entry(id);
                                                            }
                                                        >
                                                            "Modifier"
                                                        </button>
                                                        <button
                                                            class="danger-link"
                                                            type="button"
                                                            on:click=move |event| {
                                                                event.stop_propagation();
                                                                pending_delete.set(Some(id));
                                                            }
                                                        >
                                                            "Supprimer"
                                                        </button>
                                                    }
                                                }
                                            >
                                                <span class="locked-tag">"Facturée"</span>
                                            </Show>
                                        </div>
                                    </article>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }}
                </div>

                <form
                    class="activity-editor"
                    on:submit=move |event| {
                        event.prevent_default();
                        let snapshot = data.get_untracked();
                        let current_id = editing_id.get_untracked();
                        let previous = current_id.and_then(|id| {
                            snapshot.activities.iter().find(|entry| entry.id == id)
                        });
                        let Some(selected_client) = snapshot.client(client.get_untracked()) else {
                            notice.set(Some("Sélectionne un client actif.".into()));
                            return;
                        };
                        if previous.is_some_and(|entry| entry.invoice_id.is_some()) {
                            notice.set(Some("Une activité facturée ne peut pas être modifiée.".into()));
                            return;
                        }
                        let item = ActivityEntry {
                            id: current_id.unwrap_or_else(Uuid::new_v4),
                            date,
                            client_id: selected_client.id,
                            project_id: previous.and_then(|entry| entry.project_id),
                            quantity: quantity.get_untracked(),
                            unit: unit.get_untracked(),
                            rate_cents: rate.get_untracked(),
                            currency: selected_client.currency.clone(),
                            note: note.get_untracked(),
                            invoice_id: previous.and_then(|entry| entry.invoice_id),
                        };
                        match validate_activity_entry(&snapshot.activities, &item, current_id) {
                            Ok(()) => {
                                data.update(|state| {
                                    if let Some(position) = state
                                        .activities
                                        .iter()
                                        .position(|entry| entry.id == item.id)
                                    {
                                        state.activities[position] = item;
                                    } else {
                                        state.activities.push(item);
                                    }
                                });
                                let message = if current_id.is_some() {
                                    "Activité modifiée."
                                } else {
                                    "Activité ajoutée."
                                };
                                notice.set(Some(message.into()));
                                reset_form();
                            }
                            Err(error) => notice.set(Some(error)),
                        }
                    }
                >
                    <div class="activity-editor-heading">
                        <h3>{move || if editing_id.get().is_some() {
                            "Modifier l’activité"
                        } else {
                            "Nouvelle activité"
                        }}</h3>
                        <Show when=move || editing_id.get().is_some()>
                            <button class="text-button" type="button" on:click=move |_| reset_form()>
                                "Annuler la modification"
                            </button>
                        </Show>
                    </div>
                    <label>
                        "Client"
                        <select
                            prop:value=move || client.get().to_string()
                            on:change=move |event| {
                                let id = Uuid::parse_str(&select(event)).unwrap_or(Uuid::nil());
                                client.set(id);
                                if let Some(default_rate) = data
                                    .get_untracked()
                                    .client(id)
                                    .and_then(Client::default_rate)
                                {
                                    unit.set(default_rate.unit);
                                    rate.set(default_rate.amount_cents);
                                    quantity.set(if default_rate.unit == BillingUnit::Day {
                                        1.0
                                    } else {
                                        0.5
                                    });
                                }
                            }
                        >
                            {clients
                                .into_iter()
                                .map(|value| {
                                    view! {
                                        <option value=value.id.to_string() disabled=value.archived>
                                            {if value.archived {
                                                format!("{} (archivé)", value.company_name)
                                            } else {
                                                value.company_name
                                            }}
                                        </option>
                                    }
                                })
                                .collect_view()}
                        </select>
                    </label>
                    <div class="form-row">
                        <label>
                            "Unité"
                            <select
                                prop:value=move || if unit.get() == BillingUnit::Day {
                                    "day"
                                } else {
                                    "hour"
                                }
                                on:change=move |event| {
                                    let is_day = select(event) == "day";
                                    let next_unit = if is_day {
                                        BillingUnit::Day
                                    } else {
                                        BillingUnit::Hour
                                    };
                                    unit.set(next_unit);
                                    quantity.set(if is_day { 1.0 } else { 0.5 });
                                    if let Some(amount) = client_rate_for_unit(
                                        &data.get_untracked(),
                                        client.get_untracked(),
                                        next_unit,
                                    ) {
                                        rate.set(amount);
                                    } else {
                                        rate.set(0);
                                        notice.set(Some(format!(
                                            "Aucun tarif {} configuré pour ce client. Renseigne le tarif HT.",
                                            if is_day { "journalier" } else { "horaire" }
                                        )));
                                    }
                                }
                            >
                                <option value="day">"Jour"</option>
                                <option value="hour">"Heure"</option>
                            </select>
                        </label>
                        <label>
                            "Quantité"
                            {move || if unit.get() == BillingUnit::Day {
                                view! {
                                    <select
                                        prop:value=move || quantity.get().to_string()
                                        on:change=move |event| {
                                            quantity.set(select(event).parse().unwrap_or(1.0))
                                        }
                                    >
                                        <option value="1">"1 journée"</option>
                                        <option value="0.5">"0,5 journée"</option>
                                    </select>
                                }
                                .into_any()
                            } else {
                                view! {
                                    <input
                                        type="number"
                                        min="0.5"
                                        max="24"
                                        step="0.5"
                                        prop:value=move || quantity.get()
                                        on:input=move |event| {
                                            quantity.set(input(event).parse().unwrap_or(0.5))
                                        }
                                    />
                                }
                                .into_any()
                            }}
                        </label>
                    </div>
                    <label>
                        "Tarif HT"
                        <input
                            prop:value=move || money_input(rate.get())
                            on:input=move |event| rate.set(cents(&input(event)))
                        />
                    </label>
                    <label>
                        "Description"
                        <textarea
                            rows="3"
                            prop:value=move || note.get()
                            on:input=move |event| note.set(textarea(event))
                        ></textarea>
                    </label>
                    <div class="activity-form-actions">
                        <button class="primary-button wide" type="submit">
                            {move || if editing_id.get().is_some() {
                                "Enregistrer les modifications"
                            } else {
                                "Ajouter l’activité"
                            }}
                        </button>
                    </div>
                </form>
                <Show when=move || pending_delete.get().is_some()>
                    <div class="confirm-overlay" role="presentation">
                        <section class="confirm-dialog" role="alertdialog" aria-modal="true" aria-labelledby="activity-delete-title">
                            <small>"Confirmation"</small>
                            <h3 id="activity-delete-title">"Supprimer cette activité ?"</h3>
                            <p>"Elle disparaîtra de la journée, du calendrier et du CRA. Cette action est définitive."</p>
                            <div class="confirm-actions">
                                <button
                                    class="secondary-button"
                                    type="button"
                                    on:click=move |_| pending_delete.set(None)
                                >
                                    "Annuler"
                                </button>
                                <button
                                    class="danger-button"
                                    type="button"
                                    on:click=move |_| {
                                        let Some(id) = pending_delete.get_untracked() else {
                                            return;
                                        };
                                        let result = data.try_update(|state| state.delete_activity(id));
                                        pending_delete.set(None);
                                        match result {
                                            Some(Ok(())) => {
                                                if editing_id.get_untracked() == Some(id) {
                                                    reset_form();
                                                }
                                                notice.set(Some("Activité supprimée.".into()));
                                            }
                                            Some(Err(error)) => notice.set(Some(error)),
                                            None => notice.set(Some("Suppression impossible.".into())),
                                        }
                                    }
                                >
                                    "Supprimer définitivement"
                                </button>
                            </div>
                        </section>
                    </div>
                </Show>
            </aside>
        </>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClientTab {
    Active,
    Archived,
}
#[component]
fn Clients(
    data: RwSignal<AppData>,
    editing: RwSignal<Option<Option<Uuid>>>,
    notice: RwSignal<Option<String>>,
) -> impl IntoView {
    let tab = RwSignal::new(ClientTab::Active);
    view! {<section class="page"><div class="page-heading"><div><h1>"Clients"</h1><p>"Coordonnées, devises et archivage."</p></div><button class="primary-button" on:click=move |_|editing.set(Some(None))>"+ Nouveau client"</button></div><div class="segmented tabs"><button class:active=move||tab.get()==ClientTab::Active on:click=move |_|tab.set(ClientTab::Active)>"Actifs"</button><button class:active=move||tab.get()==ClientTab::Archived on:click=move |_|tab.set(ClientTab::Archived)>"Archivés"</button></div><div class="client-grid">{move||data.get().clients.into_iter().filter(|c|c.archived==(tab.get()==ClientTab::Archived)).map(|c|{let id=c.id;let archived=c.archived;view!{<article class="client-card clickable-row" on:click=move |_|editing.set(Some(Some(id)))><div><span class="avatar">{c.company_name.chars().take(2).collect::<String>()}</span><div><h3>{c.company_name}</h3><p>{c.billing_email}</p></div></div><dl><div><dt>"Adresse"</dt><dd>{c.address.compact()}</dd></div><div><dt>"SIREN / TVA"</dt><dd>{format!("{} · {}",c.siren,c.vat_number)}</dd></div><div><dt>"Devise"</dt><dd>{c.currency}</dd></div></dl><button class="secondary-button compact" on:click=move|e|{e.stop_propagation();data.update(|d|if let Some(c)=d.clients.iter_mut().find(|c|c.id==id){c.archived= !archived});notice.set(Some(if archived{"Client désarchivé.".into()}else{"Client archivé.".into()}))}>{if archived{"Désarchiver"}else{"Archiver"}}</button></article>}}).collect_view()}</div></section>}
}

#[component]
fn ClientModal(
    data: RwSignal<AppData>,
    editing: RwSignal<Option<Option<Uuid>>>,
    id: Option<Uuid>,
    notice: RwSignal<Option<String>>,
) -> impl IntoView {
    let old = id.and_then(|id| data.get_untracked().client(id).cloned());
    let name = RwSignal::new(old.as_ref().map(|c| c.name.clone()).unwrap_or_default());
    let company = RwSignal::new(
        old.as_ref()
            .map(|c| c.company_name.clone())
            .unwrap_or_default(),
    );
    let email = RwSignal::new(
        old.as_ref()
            .map(|c| c.billing_email.clone())
            .unwrap_or_default(),
    );
    let line = RwSignal::new(
        old.as_ref()
            .map(|c| c.address.line1.clone())
            .unwrap_or_default(),
    );
    let postal = RwSignal::new(
        old.as_ref()
            .map(|c| c.address.postal_code.clone())
            .unwrap_or_default(),
    );
    let city = RwSignal::new(
        old.as_ref()
            .map(|c| c.address.city.clone())
            .unwrap_or_default(),
    );
    let country = RwSignal::new(
        old.as_ref()
            .map(|c| c.address.country_code.clone())
            .unwrap_or_else(|| "FR".into()),
    );
    let siren = RwSignal::new(old.as_ref().map(|c| c.siren.clone()).unwrap_or_default());
    let vat = RwSignal::new(
        old.as_ref()
            .map(|c| c.vat_number.clone())
            .unwrap_or_default(),
    );
    let currency = RwSignal::new(
        old.as_ref()
            .map(|c| c.currency.clone())
            .unwrap_or_else(|| data.get_untracked().profile.currency),
    );
    let terms = RwSignal::new(old.as_ref().map(|c| c.payment_terms_days).unwrap_or(30));
    let reference = RwSignal::new(
        old.as_ref()
            .map(|c| c.invoice_reference.clone())
            .unwrap_or_default(),
    );
    let rate = RwSignal::new(
        old.as_ref()
            .and_then(Client::default_rate)
            .map(|r| r.amount_cents)
            .unwrap_or(50_000),
    );
    let unit = RwSignal::new(
        old.as_ref()
            .and_then(Client::default_rate)
            .map(|r| r.unit)
            .unwrap_or(BillingUnit::Day),
    );
    let archived = old.as_ref().is_some_and(|c| c.archived);
    let pending_delete = RwSignal::new(false);
    view! {<><button class="scrim" on:click=move |_|editing.set(None)></button><aside class="drawer client-drawer"><div class="drawer-header"><div><small>"Client"</small><h2>{if id.is_some(){"Modifier"}else{"Nouveau client"}}</h2></div><button class="icon-button" on:click=move |_|editing.set(None)>"×"</button></div><form on:submit=move|e|{e.prevent_default();if company.get().trim().is_empty(){notice.set(Some("La raison sociale est obligatoire.".into()));return}let item=Client{id:id.unwrap_or_else(Uuid::new_v4),name:name.get(),company_name:company.get(),billing_email:email.get(),address:PostalAddress{line1:line.get(),postal_code:postal.get(),city:city.get(),country_code:country.get().to_uppercase(),..Default::default()},billing_address:None,delivery_address:None,siren:siren.get(),vat_number:vat.get(),currency:currency.get().to_uppercase(),payment_terms_days:terms.get(),invoice_reference:reference.get(),rates:vec![Rate{id:old.as_ref().and_then(Client::default_rate).map(|r|r.id).unwrap_or_else(Uuid::new_v4),label:"Tarif principal".into(),unit:unit.get(),amount_cents:rate.get(),is_default:true}],custom_fields:old.as_ref().map(|c|c.custom_fields.clone()).unwrap_or_default(),archived};data.update(|d|if let Some(p)=d.clients.iter().position(|c|c.id==item.id){d.clients[p]=item}else{d.clients.push(item)});editing.set(None);notice.set(Some("Client enregistré.".into()))}><div class="form-row"><label>"Contact"<input required prop:value=move||name.get() on:input=move|e|name.set(input(e))/></label><label>"Raison sociale"<input required prop:value=move||company.get() on:input=move|e|company.set(input(e))/></label></div><label>"Email"<input type="email" prop:value=move||email.get() on:input=move|e|email.set(input(e))/></label><label>"Adresse"<input prop:value=move||line.get() on:input=move|e|line.set(input(e))/></label><div class="form-row"><label>"Code postal"<input prop:value=move||postal.get() on:input=move|e|postal.set(input(e))/></label><label>"Ville"<input prop:value=move||city.get() on:input=move|e|city.set(input(e))/></label></div><div class="form-row"><label>"Pays ISO"<input maxlength="2" prop:value=move||country.get() on:input=move|e|country.set(input(e))/></label><label>"Devise ISO 4217"<input list="currencies" maxlength="3" prop:value=move||currency.get() on:input=move|e|currency.set(input(e))/><datalist id="currencies"><option value="EUR"/><option value="USD"/><option value="GBP"/><option value="CHF"/><option value="CAD"/><option value="MAD"/></datalist></label></div><div class="form-row"><label>"SIREN"<input prop:value=move||siren.get() on:input=move|e|siren.set(input(e))/></label><label>"TVA"<input prop:value=move||vat.get() on:input=move|e|vat.set(input(e))/></label></div><label>"Référence de commande"<input prop:value=move||reference.get() on:input=move|e|reference.set(input(e))/></label><div class="form-row"><label>"Délai (jours)"<input type="number" prop:value=move||terms.get() on:input=move|e|terms.set(input(e).parse().unwrap_or(30))/></label><label>"Unité"<select prop:value=move||if unit.get()==BillingUnit::Day{"day"}else{"hour"} on:change=move|e|unit.set(if select(e)=="day"{BillingUnit::Day}else{BillingUnit::Hour})><option value="day">"Jour"</option><option value="hour">"Heure"</option></select></label></div><label>"Tarif HT"<input prop:value=move||money_input(rate.get()) on:input=move|e|rate.set(cents(&input(e)))/></label><button class="primary-button wide" type="submit">"Enregistrer"</button><Show when=move||id.is_some()><button class="danger-button wide" type="button" on:click=move |_|{let Some(cid)=id else{return};if !data.get().can_delete_client(cid){notice.set(Some("Suppression refusée : client référencé.".into()));return}pending_delete.set(true)}>"Supprimer définitivement"</button></Show></form><Show when=move||pending_delete.get()><div class="confirm-overlay" role="presentation"><section class="confirm-dialog" role="alertdialog" aria-modal="true" aria-labelledby="client-delete-title"><small>"Confirmation"</small><h3 id="client-delete-title">"Supprimer définitivement ce client ?"</h3><p>"Cette action est irréversible. Le client ne pourra être supprimé que s’il n’est lié à aucune activité ni facture."</p><div class="confirm-actions"><button class="secondary-button" type="button" on:click=move |_|pending_delete.set(false)>"Annuler"</button><button class="danger-button" type="button" on:click=move |_|{let Some(cid)=id else{return};let result=data.try_update(|state|state.delete_client(cid));pending_delete.set(false);match result{Some(Ok(()))=>{editing.set(None);notice.set(Some("Client supprimé.".into()))},Some(Err(error))=>notice.set(Some(error)),None=>notice.set(Some("Suppression impossible.".into()))}}>"Supprimer le client"</button></div></section></div></Show></aside></>}
}

fn invoice_action_result(
    result: Option<Result<(), String>>,
    success: &str,
    notice: RwSignal<Option<String>>,
) {
    notice.set(Some(match result {
        Some(Ok(())) => success.into(),
        Some(Err(error)) => error,
        None => "Action impossible.".into(),
    }));
}

fn ask_correction_reason() -> Option<String> {
    web_sys::window()
        .and_then(|window| {
            window
                .prompt_with_message_and_default(
                    "Indique le motif précis de la correction :",
                    "Erreur à corriger",
                )
                .ok()
                .flatten()
        })
        .map(|reason| reason.trim().to_string())
        .filter(|reason| !reason.is_empty())
}

#[component]
fn Invoices(
    data: RwSignal<AppData>,
    selected: RwSignal<Option<Uuid>>,
    editing: RwSignal<Option<Option<Uuid>>>,
    notice: RwSignal<Option<String>>,
) -> impl IntoView {
    let own_page = RwSignal::new(Page::Invoices);
    view! {
        <section class="page">
            <div class="page-heading">
                <div>
                    <h1>"Factures"</h1>
                    <p>"Lignes détaillées, statuts et trois modèles."</p>
                </div>
                <button class="primary-button" on:click=move |_| editing.set(Some(None))>
                    "+ Nouvelle facture"
                </button>
            </div>
            <InvoiceTable data=data selected=selected page=own_page limit=usize::MAX/>
            {move || {
                selected
                    .get()
                    .and_then(|id| data.get().invoice(id).cloned())
                    .map(|invoice| {
                        let id = invoice.id;
                        let currency = invoice.currency.clone();
                        let is_draft = invoice.status == InvoiceStatus::Draft;
                        let can_send = invoice.status == InvoiceStatus::Issued;
                        let can_pay = matches!(
                            invoice.status,
                            InvoiceStatus::Issued | InvoiceStatus::Sent | InvoiceStatus::Overdue
                        ) && invoice.kind != InvoiceKind::CreditNote;
                        let can_mark_overdue = matches!(
                            invoice.status,
                            InvoiceStatus::Issued | InvoiceStatus::Sent
                        );
                        let can_correct = invoice.is_locked()
                            && invoice.kind != InvoiceKind::CreditNote;
                        let paid_cents = data.get().invoice_paid_cents(id);
                        let remaining_cents = (invoice.total_cents() - paid_cents).max(0);
                        let reminder_count = data
                            .get()
                            .reminders
                            .iter()
                            .filter(|reminder| reminder.invoice_id == id)
                            .count();
                        let can_remind = invoice.is_locked()
                            && invoice.kind != InvoiceKind::CreditNote
                            && invoice.status != InvoiceStatus::Paid;
                        let show_collection = !is_draft && invoice.kind != InvoiceKind::CreditNote;
                        let collection_currency = currency.clone();
                        let has_source = invoice.source_invoice_id.is_some();
                        let correction_reason = invoice.correction_reason.clone();
                        let payment_terms = invoice.terms.payment_terms_text.clone();
                        let late_penalties = invoice.terms.late_penalty_text.clone();
                        let tax_exemption = invoice
                            .items
                            .first()
                            .map(|item| item.tax_exemption.clone())
                            .unwrap_or_default();
                        let electronic_report = electronic_readiness(&invoice, &data.get());
                        let electronic_ready = electronic_report.ready();
                        let electronic_blocking = electronic_report.blocking.join(" · ");
                        let electronic_warnings = electronic_report.warnings.join(" · ");
                        view! {
                            <div class="modal-scrim invoice-preview-scrim">
                                <article class=format!(
                                    "invoice-preview {}",
                                    invoice.template.css_class()
                                )>
                                    <div class="modal-header">
                                        <div>
                                            <small>{format!(
                                                "{} · {}",
                                                invoice.template.label(),
                                                invoice.status.label()
                                            )}</small>
                                            <h2>{format!(
                                                "{} {}",
                                                invoice.kind.label(),
                                                invoice.number
                                            )}</h2>
                                        </div>
                                        <button
                                            class="icon-button"
                                            on:click=move |_| selected.set(None)
                                        >
                                            "×"
                                        </button>
                                    </div>
                                    <Show when=move || has_source>
                                        <div class="correction-reference">
                                            <strong>"Document correctif lié"</strong>
                                            <span>{correction_reason.clone()}</span>
                                        </div>
                                    </Show>
                                    <div class="invoice-parties">
                                        <div>
                                            <strong>{invoice.issuer.legal_name.clone()}</strong>
                                            <p>{invoice.issuer.address.compact()}</p>
                                            <small>{format!(
                                                "SIREN {} · SIRET {} · TVA {}",
                                                invoice.issuer.siren,
                                                invoice.issuer.siret,
                                                invoice.issuer.vat_number
                                            )}</small>
                                        </div>
                                        <div>
                                            <strong>{invoice.customer.legal_name.clone()}</strong>
                                            <p>{invoice.customer.address.compact()}</p>
                                            <small>{invoice.customer.vat_number.clone()}</small>
                                        </div>
                                    </div>
                                    <table class="invoice-lines">
                                        <thead>
                                            <tr>
                                                <th>"Description"</th>
                                                <th>"Qté"</th>
                                                <th>"Unité"</th>
                                                <th>"Prix HT"</th>
                                                <th>"TVA"</th>
                                                <th>"HT"</th>
                                            </tr>
                                        </thead>
                                        <tbody>
                                            {invoice
                                                .items
                                                .clone()
                                                .into_iter()
                                                .map(|item| {
                                                    view! {
                                                        <tr>
                                                            <td>{item.description.clone()}</td>
                                                            <td>{format!("{:.2}", item.quantity)}</td>
                                                            <td>{item.unit.label()}</td>
                                                            <td>{format_money(
                                                                item.unit_price_cents,
                                                                &currency
                                                            )}</td>
                                                            <td>{format!(
                                                                "{:.2}%",
                                                                item.tax_rate_basis_points as f64 / 100.0
                                                            )}</td>
                                                            <td>{format_money(
                                                                item.subtotal_cents(),
                                                                &currency
                                                            )}</td>
                                                        </tr>
                                                    }
                                                })
                                                .collect_view()}
                                        </tbody>
                                    </table>
                                    <div class="invoice-totals">
                                        <span>{format!(
                                            "HT {}",
                                            format_money(invoice.subtotal_cents(), &currency)
                                        )}</span>
                                        <span>{format!(
                                            "TVA {}",
                                            format_money(invoice.tax_cents(), &currency)
                                        )}</span>
                                        <strong>{format!(
                                            "TTC {}",
                                            format_money(invoice.total_cents(), &currency)
                                        )}</strong>
                                    </div>
                                    <Show when=move || show_collection>
                                        <div class="collection-summary">
                                            <div><span>"Encaissé"</span><strong>{format_money(paid_cents, &collection_currency)}</strong></div>
                                            <div><span>"Solde restant"</span><strong>{format_money(remaining_cents, &collection_currency)}</strong></div>
                                            <div><span>"Relances"</span><strong>{reminder_count}</strong></div>
                                        </div>
                                    </Show>
                                    <div class="legal-copy">
                                        <p>{payment_terms.clone()}</p>
                                        <p>{late_penalties.clone()}</p>
                                        <p>{tax_exemption.clone()}</p>
                                    </div>
                                    <div class:electronic-ready=electronic_ready class:electronic-blocked=!electronic_ready class="electronic-readiness">
                                        <div>
                                            <strong>{if electronic_ready { "Prête pour un export UBL 2.1" } else { "Export électronique à compléter" }}</strong>
                                            <p>{if electronic_ready { electronic_warnings.clone() } else { electronic_blocking.clone() }}</p>
                                        </div>
                                        <span>{if electronic_ready { "Prête" } else { "À vérifier" }}</span>
                                    </div>
                                    <div class="preview-actions">
                                        <Show when=move || is_draft>
                                            <button
                                                class="secondary-button"
                                                on:click=move |_| {
                                                    selected.set(None);
                                                    editing.set(Some(Some(id)));
                                                }
                                            >
                                                "Modifier le brouillon"
                                            </button>
                                            <button
                                                class="primary-button"
                                                on:click=move |_| {
                                                    let result = data.try_update(|state| {
                                                        state.issue_invoice(id)
                                                    });
                                                    invoice_action_result(
                                                        result,
                                                        "Document émis et verrouillé.",
                                                        notice,
                                                    );
                                                }
                                            >
                                                "Émettre et verrouiller"
                                            </button>
                                        </Show>
                                        <Show when=move || can_send>
                                            <button
                                                class="secondary-button"
                                                on:click=move |_| {
                                                    let result = data.try_update(|state| {
                                                        state.update_invoice_status(
                                                            id,
                                                            InvoiceStatus::Sent,
                                                            Local::now().date_naive(),
                                                        )
                                                    });
                                                    invoice_action_result(
                                                        result,
                                                        "Document marqué comme envoyé.",
                                                        notice,
                                                    );
                                                }
                                            >
                                                "Marquer envoyée"
                                            </button>
                                        </Show>
                                        <Show when=move || can_mark_overdue>
                                            <button
                                                class="secondary-button"
                                                on:click=move |_| {
                                                    let result = data.try_update(|state| {
                                                        state.update_invoice_status(
                                                            id,
                                                            InvoiceStatus::Overdue,
                                                            Local::now().date_naive(),
                                                        )
                                                    });
                                                    invoice_action_result(
                                                        result,
                                                        "Document marqué en retard.",
                                                        notice,
                                                    );
                                                }
                                            >
                                                "Marquer en retard"
                                            </button>
                                        </Show>
                                        <Show when=move || can_pay>
                                            <button
                                                class="secondary-button"
                                                on:click=move |_| {
                                                    let Some(amount) = web_sys::window()
                                                        .and_then(|window| window.prompt_with_message_and_default(
                                                            "Montant encaissé :",
                                                            &money_input(remaining_cents),
                                                        ).ok().flatten()) else { return; };
                                                    let reference = web_sys::window()
                                                        .and_then(|window| window.prompt_with_message_and_default(
                                                            "Référence du paiement (optionnelle) :",
                                                            "Virement",
                                                        ).ok().flatten())
                                                        .unwrap_or_default();
                                                    match data.try_update(|state| state.record_payment(
                                                        id,
                                                        cents(&amount),
                                                        Local::now().date_naive(),
                                                        "Virement",
                                                        &reference,
                                                    )) {
                                                        Some(Ok(_)) => notice.set(Some("Paiement enregistré dans l’historique.".into())),
                                                        Some(Err(error)) => notice.set(Some(error)),
                                                        None => notice.set(Some("Paiement impossible.".into())),
                                                    }
                                                }
                                            >
                                                "Enregistrer un paiement"
                                            </button>
                                        </Show>
                                        <Show when=move || can_remind>
                                            <button class="secondary-button" on:click=move |_| {
                                                let note = web_sys::window()
                                                    .and_then(|window| window.prompt_with_message_and_default(
                                                        "Note de relance :",
                                                        "Relance amiable envoyée",
                                                    ).ok().flatten())
                                                    .unwrap_or_default();
                                                match data.try_update(|state| state.record_reminder(
                                                    id,
                                                    Local::now().date_naive(),
                                                    "Email",
                                                    &note,
                                                )) {
                                                    Some(Ok(_)) => notice.set(Some("Relance journalisée.".into())),
                                                    Some(Err(error)) => notice.set(Some(error)),
                                                    None => notice.set(Some("Relance impossible.".into())),
                                                }
                                            }>"Journaliser une relance"</button>
                                        </Show>
                                        <Show when=move || can_correct>
                                            <button
                                                class="secondary-button"
                                                on:click=move |_| {
                                                    let Some(reason) = ask_correction_reason() else {
                                                        return;
                                                    };
                                                    let result = data.try_update(|state| {
                                                        state.create_credit_note_draft(
                                                            id,
                                                            &reason,
                                                            Local::now().date_naive(),
                                                        )
                                                    });
                                                    match result {
                                                        Some(Ok(created)) => {
                                                            selected.set(None);
                                                            editing.set(Some(Some(created)));
                                                            notice.set(Some(
                                                                "Avoir brouillon créé et lié à la facture d’origine."
                                                                    .into(),
                                                            ));
                                                        }
                                                        Some(Err(error)) => notice.set(Some(error)),
                                                        None => notice.set(Some("Action impossible.".into())),
                                                    }
                                                }
                                            >
                                                "Créer un avoir"
                                            </button>
                                            <button
                                                class="secondary-button"
                                                on:click=move |_| {
                                                    let Some(reason) = ask_correction_reason() else {
                                                        return;
                                                    };
                                                    let result = data.try_update(|state| {
                                                        state.create_corrective_invoice_draft(
                                                            id,
                                                            &reason,
                                                            Local::now().date_naive(),
                                                        )
                                                    });
                                                    match result {
                                                        Some(Ok(created)) => {
                                                            selected.set(None);
                                                            editing.set(Some(Some(created)));
                                                            notice.set(Some(
                                                                "Facture rectificative brouillon créée et liée."
                                                                    .into(),
                                                            ));
                                                        }
                                                        Some(Err(error)) => notice.set(Some(error)),
                                                        None => notice.set(Some("Action impossible.".into())),
                                                    }
                                                }
                                            >
                                                "Créer une rectificative"
                                            </button>
                                        </Show>
                                        <button
                                            class="primary-button"
                                            on:click=move |_| {
                                                let snapshot = data.get();
                                                if let Some(invoice) = snapshot.invoice(id) {
                                                    let bytes = build_invoice_pdf(invoice, &snapshot);
                                                    let filename = format!(
                                                        "{}-{}.pdf",
                                                        invoice.kind.label().to_lowercase().replace(' ', "-"),
                                                        invoice.number
                                                    );
                                                    spawn_local(async move {
                                                        let message = match download(
                                                            filename,
                                                            "application/pdf",
                                                            bytes,
                                                        )
                                                        .await
                                                        {
                                                            Ok(()) => "PDF téléchargé.".into(),
                                                            Err(error) => error,
                                                        };
                                                        notice.set(Some(message));
                                                    });
                                                }
                                            }
                                        >
                                            "Télécharger le PDF"
                                        </button>
                                        <button
                                            class="secondary-button"
                                            on:click=move |_| {
                                                let snapshot = data.get();
                                                let Some(current) = snapshot.invoice(id) else { return; };
                                                match build_ubl_xml(current, &snapshot) {
                                                    Ok(bytes) => {
                                                        let filename = format!("{}-{}.xml", current.kind.label().to_lowercase().replace(' ', "-"), current.number);
                                                        spawn_local(async move {
                                                            let message = match download(filename, "application/xml", bytes).await {
                                                                Ok(()) => "Export UBL 2.1 préparatoire téléchargé.".into(),
                                                                Err(error) => error,
                                                            };
                                                            notice.set(Some(message));
                                                        });
                                                    }
                                                    Err(error) => notice.set(Some(format!("Export UBL impossible : {error}"))),
                                                }
                                            }
                                        >
                                            "Exporter UBL 2.1"
                                        </button>
                                    </div>
                                </article>
                            </div>
                        }
                    })
            }}
        </section>
    }
}

fn blank_invoice(data: &AppData) -> Invoice {
    let today = Local::now().date_naive();
    let c = data.clients.iter().find(|c| !c.archived);
    Invoice {
        id: Uuid::new_v4(),
        number: data.next_invoice_number(today),
        client_id: c.map(|c| c.id).unwrap_or(Uuid::nil()),
        issuer: data.profile.party_snapshot(),
        customer: c.map(Client::party_snapshot).unwrap_or_default(),
        delivery_address: c.and_then(|client| client.delivery_address.clone()),
        issue_date: today,
        due_date: today + Duration::days(c.map(|c| c.payment_terms_days).unwrap_or(30) as i64),
        service_date: today,
        period_start: NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap(),
        period_end: today,
        currency: c
            .map(|c| c.currency.clone())
            .unwrap_or_else(|| data.profile.currency.clone()),
        status: InvoiceStatus::Draft,
        kind: InvoiceKind::Invoice,
        source_invoice_id: None,
        correction_reason: String::new(),
        paid_at: None,
        template: data.profile.default_invoice_template,
        items: vec![InvoiceItem {
            id: Uuid::new_v4(),
            description: "Prestation".into(),
            quantity: 1.0,
            unit: InvoiceUnit::Item,
            unit_price_cents: 0,
            tax_rate_basis_points: if data.profile.tax_mode == TaxMode::Exempt {
                0
            } else {
                data.profile.default_tax_rate_basis_points
            },
            tax_exemption: data.profile.vat_exemption_text.clone(),
            source_activity_ids: vec![],
        }],
        purchase_order: c.map(|c| c.invoice_reference.clone()).unwrap_or_default(),
        operation_category: "Prestation de services".into(),
        vat_on_debits: data.profile.vat_on_debits,
        note: String::new(),
        custom_fields: vec![],
        terms: data.profile.legal_terms_snapshot(),
        locked_at: None,
        updated_at: Utc::now().to_rfc3339(),
        revision_count: 0,
    }
}

#[component]
fn InvoiceModal(
    data: RwSignal<AppData>,
    editing: RwSignal<Option<Option<Uuid>>>,
    selected: RwSignal<Option<Uuid>>,
    id: Option<Uuid>,
    notice: RwSignal<Option<String>>,
) -> impl IntoView {
    let original = id.and_then(|id| data.get_untracked().invoice(id).cloned());
    let original_client_id = original.as_ref().map(|invoice| invoice.client_id);
    let invoice = RwSignal::new(
        original
            .clone()
            .unwrap_or_else(|| blank_invoice(&data.get_untracked())),
    );
    let import = move |_| {
        let current = invoice.get();
        let imported_ids = current.source_activity_ids();
        let mut groups = BTreeMap::<(String, BillingUnit, i64, String), (f64, Vec<Uuid>)>::new();
        for e in data
            .get()
            .activities
            .into_iter()
            .filter(|e| activity_can_be_imported(e, current.client_id, id, &imported_ids))
        {
            let key = (
                if e.note.is_empty() {
                    "Prestation".into()
                } else {
                    e.note
                },
                e.unit,
                e.rate_cents,
                e.currency,
            );
            let g = groups.entry(key).or_default();
            g.0 += e.quantity;
            g.1.push(e.id)
        }
        if groups.is_empty() {
            notice.set(Some("Aucune nouvelle activité à importer.".into()));
            return;
        }
        invoice.update(|v| {
            v.items.retain(|x| x.unit_price_cents != 0);
            for ((desc, unit, rate, currency), (qty, ids)) in groups.clone() {
                if currency == v.currency {
                    v.items.push(InvoiceItem {
                        id: Uuid::new_v4(),
                        description: desc,
                        quantity: qty,
                        unit: unit.into(),
                        unit_price_cents: rate,
                        tax_rate_basis_points: if data.get().profile.tax_mode == TaxMode::Exempt {
                            0
                        } else {
                            data.get().profile.default_tax_rate_basis_points
                        },
                        tax_exemption: data.get().profile.vat_exemption_text,
                        source_activity_ids: ids,
                    })
                }
            }
        });
        notice.set(Some("Activités importées.".into()))
    };
    view! {<><button class="scrim" on:click=move |_|editing.set(None)></button><aside class="drawer invoice-editor"><div class="drawer-header"><div><small>{move||invoice.get().kind.label()}</small><h2>{if id.is_some(){"Modifier le brouillon"}else{"Nouveau brouillon"}}</h2></div><button class="icon-button" on:click=move |_|editing.set(None)>"×"</button></div><form on:submit=move|e|{e.prevent_default();if original.as_ref().is_some_and(Invoice::is_locked){notice.set(Some("Modification refusée : ce document est émis et verrouillé. Crée un avoir ou une rectificative.".into()));editing.set(None);return}let mut v=invoice.get();let d=data.get();if v.client_id==Uuid::nil()||v.items.is_empty(){notice.set(Some("Client et lignes obligatoires.".into()));return}if d.invoices.iter().any(|x|x.id!=v.id&&x.number==v.number){notice.set(Some("Numéro déjà utilisé.".into()));return}let ordered=d.invoices.iter().filter(|x|x.id!=v.id).all(|x|(x.issue_date<=v.issue_date||x.number>=v.number)&&(x.issue_date>=v.issue_date||x.number<=v.number));if !ordered{notice.set(Some("Séquence chronologique invalide.".into()));return}v.status=InvoiceStatus::Draft;v.paid_at=None;v.locked_at=None;v.updated_at=Utc::now().to_rfc3339();v.revision_count=original.as_ref().map(|x|x.revision_count+1).unwrap_or(0);let new_ids=v.source_activity_ids();let old_ids=original.as_ref().map(Invoice::source_activity_ids).unwrap_or_default();let saved=v.id;data.update(|d|{for a in &mut d.activities{if old_ids.contains(&a.id){a.invoice_id=None}if new_ids.contains(&a.id){a.invoice_id=Some(saved)}}if let Some(p)=d.invoices.iter().position(|x|x.id==saved){d.invoices[p]=v}else{d.invoices.insert(0,v)}d.record_audit("invoice",saved,"draft_saved","Brouillon enregistré")});editing.set(None);selected.set(Some(saved));notice.set(Some("Brouillon enregistré. Vérifie-le puis utilise Émettre et verrouiller.".into()))}><div class="form-row"><label>"Numéro"<input required prop:value=move||invoice.get().number on:input=move|e|invoice.update(|v|v.number=input(e))/></label><label>"Client"<select prop:value=move||invoice.get().client_id.to_string() on:change=move|e|{let id=Uuid::parse_str(&select(e)).unwrap_or(Uuid::nil());if let Some(c)=data.get().client(id).cloned(){invoice.update(|v|{v.client_id=id;v.customer=c.party_snapshot();v.currency=c.currency;v.purchase_order=c.invoice_reference;v.due_date=v.issue_date+Duration::days(c.payment_terms_days as i64)})}}>{move||data.get().clients.into_iter().filter(|c|!c.archived||Some(c.id)==original_client_id).map(|c|view!{<option value=c.id.to_string()>{c.company_name}</option>}).collect_view()}</select></label></div><div class="form-row"><label>"Émission"<input type="date" prop:value=move||invoice.get().issue_date.to_string() on:input=move|e|if let Ok(d)=NaiveDate::parse_from_str(&input(e),"%Y-%m-%d"){invoice.update(|v|v.issue_date=d)}/></label><label>"Prestation"<input type="date" prop:value=move||invoice.get().service_date.to_string() on:input=move|e|if let Ok(d)=NaiveDate::parse_from_str(&input(e),"%Y-%m-%d"){invoice.update(|v|v.service_date=d)}/></label></div><div class="form-row"><label>"Échéance"<input type="date" prop:value=move||invoice.get().due_date.to_string() on:input=move|e|if let Ok(d)=NaiveDate::parse_from_str(&input(e),"%Y-%m-%d"){invoice.update(|v|v.due_date=d)}/></label><label>"Devise"<input maxlength="3" prop:value=move||invoice.get().currency on:input=move|e|invoice.update(|v|v.currency=input(e).to_uppercase())/></label></div><div class="form-row"><label>"Statut"<input disabled value="Brouillon — émission depuis l’aperçu"/></label><label>"Modèle"<select prop:value=move||format!("{:?}",invoice.get().template).to_lowercase() on:change=move|e|invoice.update(|v|v.template=match select(e).as_str(){"classic"=>InvoiceTemplate::Classic,"compact"=>InvoiceTemplate::Compact,_=>InvoiceTemplate::Modern})><option value="classic">"Classique"</option><option value="modern">"Moderne"</option><option value="compact">"Compact"</option></select></label></div><div class="line-editor-heading"><h3>"Lignes"</h3><div><button class="secondary-button compact" type="button" disabled=move||invoice.get().kind!=InvoiceKind::Invoice on:click=import>"Importer activités"</button><button class="secondary-button compact" type="button" on:click=move |_|invoice.update(|v|v.items.push(InvoiceItem{id:Uuid::new_v4(),description:String::new(),quantity:1.0,unit:InvoiceUnit::Item,unit_price_cents:0,tax_rate_basis_points:0,tax_exemption:String::new(),source_activity_ids:vec![]}))>"+ Ligne"</button></div></div><div class="invoice-item-list">{move||invoice.get().items.into_iter().enumerate().map(|(n,x)|view!{<div class="invoice-item-editor"><input aria-label="Description" value=x.description on:input=move|e|invoice.update(|v|if let Some(x)=v.items.get_mut(n){x.description=input(e)})/><input type="number" min="0.01" step="0.01" aria-label="Quantité" value=x.quantity on:input=move|e|invoice.update(|v|if let Some(x)=v.items.get_mut(n){x.quantity=input(e).parse().unwrap_or(0.0)})/><select aria-label="Unité" prop:value=format!("{:?}",x.unit).to_lowercase() on:change=move|e|invoice.update(|v|if let Some(x)=v.items.get_mut(n){x.unit=match select(e).as_str(){"day"=>InvoiceUnit::Day,"hour"=>InvoiceUnit::Hour,_=>InvoiceUnit::Item}})><option value="day">"Jour"</option><option value="hour">"Heure"</option><option value="item">"Forfait"</option></select><input aria-label="Prix HT" value=money_input(x.unit_price_cents) on:input=move|e|invoice.update(|v|if let Some(x)=v.items.get_mut(n){x.unit_price_cents=cents(&input(e))})/><input aria-label="TVA" type="number" value=x.tax_rate_basis_points as f64/100.0 on:input=move|e|invoice.update(|v|if let Some(x)=v.items.get_mut(n){x.tax_rate_basis_points=(input(e).parse::<f64>().unwrap_or(0.0)*100.0).round()as i32})/><button class="icon-button" type="button" on:click=move |_|invoice.update(|v|{if n<v.items.len(){v.items.remove(n);}})>"×"</button></div>}).collect_view()}</div><div class="drawer-total"><span>"Total TTC"</span><strong>{move||format_money(invoice.get().total_cents(),&invoice.get().currency)}</strong></div><label>"Référence"<input prop:value=move||invoice.get().purchase_order on:input=move|e|invoice.update(|v|v.purchase_order=input(e))/></label><label>"Mention / note"<textarea rows="3" prop:value=move||invoice.get().note on:input=move|e|invoice.update(|v|v.note=textarea(e))></textarea></label><button class="primary-button wide" type="submit">"Enregistrer le brouillon"</button></form></aside></>}
}

#[component]
fn Settings(
    data: RwSignal<AppData>,
    onboarding: RwSignal<bool>,
    notice: RwSignal<Option<String>>,
) -> impl IntoView {
    view! {
        <>
            <LegalSettings data=data notice=notice/>
            <CloudAccount data=data notice=notice/>
            <ElectronicSettings data=data notice=notice/>
            <DataManagement data=data onboarding=onboarding notice=notice/>
            <UpdatePanel/>
        </>
    }
}

#[component]
fn ElectronicSettings(data: RwSignal<AppData>, notice: RwSignal<Option<String>>) -> impl IntoView {
    view! {
        <section class="page electronic-settings-page">
            <div class="page-heading">
                <div><h1>"Facturation électronique"</h1><p>"Préparation locale, sans transmettre vos données à un tiers."</p></div>
                <span class="local-first-badge">"Local-first"</span>
            </div>
            <div class="electronic-timeline">
                <article><span>"01/09/2026"</span><strong>"Réception obligatoire"</strong><p>"Toutes les entreprises doivent pouvoir recevoir via une plateforme agréée."</p></article>
                <article><span>"01/09/2027"</span><strong>"Émission TPE / PME"</strong><p>"Échéance prévue pour l’émission des petites et micro-entreprises."</p></article>
            </div>
            <div class="electronic-settings-grid">
                <article class="settings-card electronic-option-card">
                    <span class="settings-card-icon">"UBL"</span>
                    <div><h2>"Export UBL 2.1 préparatoire"</h2><p>"Les factures verrouillées peuvent produire un XML structuré. Une plateforme agréée devra encore le valider et le transmettre."</p></div>
                    <span class="status-pill ready-pill">"Disponible"</span>
                </article>
                <article class="settings-card electronic-option-card">
                    <span class="settings-card-icon">"PA"</span>
                    <div><h2>"Plateforme agréée"</h2><p>"Aucun connecteur n’est activé : aucun identifiant fournisseur n’est enregistré dans Simple Free ni dans ses sauvegardes."</p></div>
                    <span class="status-pill disabled-pill">"Non connectée"</span>
                </article>
                <article class="settings-card electronic-option-card">
                    <span class="settings-card-icon">"↻"</span>
                    <div><h2>"Synchronisation multi-appareils"</h2><p>"Désactivée par défaut. La base SQLite locale et les sauvegardes restent la source de vérité jusqu’au choix d’un fournisseur."</p></div>
                    <span class="status-pill disabled-pill">"Désactivée"</span>
                </article>
            </div>
            <label class="electronic-checkbox">
                <input
                    type="checkbox"
                    prop:checked=move || data.get().profile.vat_on_debits
                    on:change=move |event| {
                        let enabled = checked(event);
                        data.update(|state| state.profile.vat_on_debits = enabled);
                        notice.set(Some(if enabled {
                            "Mention TVA sur les débits activée pour les prochains documents.".into()
                        } else {
                            "Mention TVA sur les débits désactivée pour les prochains documents.".into()
                        }));
                    }
                />
                <span><strong>"Option TVA sur les débits"</strong><small>"Active uniquement si votre entreprise a opté pour ce régime. Le choix est figé à l’émission de chaque facture."</small></span>
            </label>
            <p class="electronic-disclaimer">"Cet export facilite la préparation technique, mais ne constitue ni une certification Factur-X ni une transmission réglementaire."</p>
        </section>
    }
}

#[component]
fn DataManagement(
    data: RwSignal<AppData>,
    onboarding: RwSignal<bool>,
    notice: RwSignal<Option<String>>,
) -> impl IntoView {
    let snapshots = RwSignal::new(Vec::<persistence::SnapshotSummary>::new());
    let busy = RwSignal::new(false);
    let backup_passphrase = RwSignal::new(String::new());
    let desktop = persistence::is_desktop();

    if desktop {
        spawn_local(async move {
            if let Ok(items) = persistence::list_snapshots().await {
                snapshots.set(items);
            }
        });
    }

    view! {
        <section class="page data-management-page">
            <div class="page-heading">
                <div><h1>"Données & sauvegardes"</h1><p>"Sauvegardes portables et historique local récupérable."</p></div>
            </div>
            <div class="data-management-grid">
                <article class="settings-card">
                    <span class="settings-card-icon">"⇩"</span>
                    <div><h2>"Sauvegarde chiffrée"</h2><p>"Exporte toutes les données dans un fichier .sfbackup protégé par AES-256-GCM et une phrase secrète."</p></div>
                    <label>"Phrase secrète (12 caractères minimum)"
                        <input
                            type="password"
                            minlength="12"
                            autocomplete="new-password"
                            prop:value=move || backup_passphrase.get()
                            on:input=move |event| backup_passphrase.set(input(event))
                        />
                    </label>
                    <button class="primary-button" disabled=move || busy.get() on:click=move |_| {
                        let passphrase = backup_passphrase.get_untracked();
                        if passphrase.chars().count() < 12 {
                            notice.set(Some("Choisis une phrase secrète d’au moins 12 caractères.".into()));
                            return;
                        }
                        busy.set(true);
                        let snapshot = data.get_untracked();
                        spawn_local(async move {
                            match persistence::export_backup(&snapshot, &passphrase).await {
                                Ok(true) => {
                                    backup_passphrase.set(String::new());
                                    notice.set(Some("Sauvegarde chiffrée exportée. Conserve la phrase secrète séparément.".into()));
                                }
                                Ok(false) => {}
                                Err(error) => notice.set(Some(error)),
                            }
                            busy.set(false);
                        });
                    }>"Exporter"</button>
                </article>
                <article class="settings-card">
                    <span class="settings-card-icon">"⇧"</span>
                    <div><h2>"Restaurer"</h2><p>"Le fichier est authentifié et déchiffré avant toute modification. Les anciens JSON restent importables."</p></div>
                    <button class="secondary-button" disabled=move || busy.get() on:click=move |_| {
                        let passphrase = backup_passphrase.get_untracked();
                        busy.set(true);
                        spawn_local(async move {
                            match persistence::import_backup(&passphrase).await {
                                Ok(Some(restored)) => {
                                    data.set(restored);
                                    backup_passphrase.set(String::new());
                                    onboarding.set(false);
                                    notice.set(Some("Sauvegarde restaurée. Un snapshot de l’état précédent a été conservé.".into()));
                                    if let Ok(items) = persistence::list_snapshots().await { snapshots.set(items); }
                                }
                                Ok(None) => {}
                                Err(error) => notice.set(Some(error)),
                            }
                            busy.set(false);
                        });
                    }>"Choisir un fichier"</button>
                </article>
            </div>

            <div class="snapshot-panel">
                <div class="section-heading">
                    <div><h2>"Snapshots automatiques"</h2><p>{if desktop { "Les 30 états précédents sont conservés dans SQLite." } else { "Disponibles dans l’application desktop." }}</p></div>
                    <button class="secondary-button compact" disabled=move || !desktop || busy.get() on:click=move |_| {
                        spawn_local(async move {
                            match persistence::list_snapshots().await {
                                Ok(items) => snapshots.set(items),
                                Err(error) => notice.set(Some(error)),
                            }
                        });
                    }>"Actualiser"</button>
                </div>
                <Show when=move || !snapshots.get().is_empty() fallback=move || view! { <div class="empty-state compact-empty">"Aucun snapshot disponible pour le moment."</div> }>
                    <div class="snapshot-list">
                        {move || snapshots.get().into_iter().map(|snapshot| {
                            let id = snapshot.id;
                            view! {
                                <div class="snapshot-row">
                                    <div><strong>{format!("Snapshot #{id}")}</strong><span>{snapshot.created_at}</span></div>
                                    <span class="snapshot-reason">{snapshot.reason}</span>
                                    <button class="secondary-button compact" disabled=move || busy.get() on:click=move |_| {
                                        let confirmed = web_sys::window()
                                            .and_then(|window| window.confirm_with_message("Restaurer cet état ? L’état actuel sera conservé comme snapshot.").ok())
                                            .unwrap_or(false);
                                        if !confirmed { return; }
                                        busy.set(true);
                                        spawn_local(async move {
                                            match persistence::restore_snapshot(id).await {
                                                Ok(restored) => {
                                                    data.set(restored);
                                                    notice.set(Some("Snapshot restauré.".into()));
                                                    if let Ok(items) = persistence::list_snapshots().await { snapshots.set(items); }
                                                }
                                                Err(error) => notice.set(Some(error)),
                                            }
                                            busy.set(false);
                                        });
                                    }>"Restaurer"</button>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                </Show>
            </div>

            <div class="audit-panel">
                <div class="section-heading">
                    <div><h2>"Journal d’audit"</h2><p>"Les émissions, changements de statut et corrections restent traçables localement."</p></div>
                    <span class="audit-count">{move || format!("{} événements", data.get().audit_events.len())}</span>
                </div>
                {move || {
                    let events = data
                        .get()
                        .audit_events
                        .into_iter()
                        .rev()
                        .take(20)
                        .collect::<Vec<_>>();
                    if events.is_empty() {
                        view! { <div class="empty-state compact-empty">"Le journal commencera au premier brouillon enregistré ou document émis."</div> }.into_any()
                    } else {
                        view! {
                            <div class="audit-list">
                                {events.into_iter().map(|event| view! {
                                    <div class="audit-row">
                                        <span class="audit-dot"></span>
                                        <div>
                                            <strong>{match event.action.as_str() {
                                                "draft_saved" => "Brouillon enregistré",
                                                "issued" => "Document émis et verrouillé",
                                                "status_changed" => "Statut modifié",
                                                "credit_note_created" => "Avoir créé",
                                                "corrective_invoice_created" => "Rectificative créée",
                                                "payment_recorded" => "Paiement enregistré",
                                                "reminder_recorded" => "Relance journalisée",
                                                "project_created" => "Projet créé",
                                                "project_status_changed" => "Statut du projet modifié",
                                                "timer_started" => "Minuteur démarré",
                                                "timer_stopped" => "Temps ajouté à l’activité",
                                                "quote_created" => "Devis créé",
                                                "quote_status_changed" => "Statut du devis modifié",
                                                "quote_converted" => "Devis converti",
                                                _ => "Événement",
                                            }}</strong>
                                            <span>{event.details}</span>
                                        </div>
                                        <time>{event.occurred_at}</time>
                                    </div>
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }
                }}
            </div>

            <div class="danger-zone">
                <div><h2>"Nouvel espace vierge"</h2><p>"L’état actuel restera récupérable dans les snapshots desktop."</p></div>
                <button class="danger-button" on:click=move |_| {
                    let confirmed = web_sys::window()
                        .and_then(|window| window.confirm_with_message("Recommencer avec un espace vierge ? Exporte une sauvegarde avant de continuer.").ok())
                        .unwrap_or(false);
                    if confirmed {
                        data.set(AppData::empty());
                        onboarding.set(true);
                        notice.set(Some("Espace vierge prêt à être configuré.".into()));
                    }
                }>"Recommencer"</button>
            </div>
        </section>
    }
}

#[component]
fn LegalSettings(data: RwSignal<AppData>, notice: RwSignal<Option<String>>) -> impl IntoView {
    let p = RwSignal::new(data.get_untracked().profile);
    Effect::new(move |_| p.set(data.get().profile));
    view! {<section class="page settings-page"><div class="page-heading"><div><h1>"Réglages légaux"</h1><p>"Une copie est figée dans chaque facture."</p></div></div><form class="settings-form" on:submit=move|e|{e.prevent_default();data.update(|d|d.profile=p.get());notice.set(Some("Profil enregistré.".into()))}><div class="form-row"><label>"Nom / contact"<input prop:value=move||p.get().owner_name on:input=move|e|p.update(|p|p.owner_name=input(e))/></label><label>"Raison sociale"<input prop:value=move||p.get().business_name on:input=move|e|p.update(|p|p.business_name=input(e))/></label></div><div class="form-row"><label>"Forme juridique"<input prop:value=move||p.get().legal_form on:input=move|e|p.update(|p|p.legal_form=input(e))/></label><label>"Email"<input type="email" prop:value=move||p.get().email on:input=move|e|p.update(|p|p.email=input(e))/></label></div><label>"Adresse"<input prop:value=move||p.get().address.line1 on:input=move|e|p.update(|p|p.address.line1=input(e))/></label><div class="form-row"><label>"Code postal"<input prop:value=move||p.get().address.postal_code on:input=move|e|p.update(|p|p.address.postal_code=input(e))/></label><label>"Ville"<input prop:value=move||p.get().address.city on:input=move|e|p.update(|p|p.address.city=input(e))/></label></div><div class="form-row"><label>"SIREN"<input prop:value=move||p.get().siren on:input=move|e|p.update(|p|p.siren=input(e))/></label><label>"SIRET"<input prop:value=move||p.get().siret on:input=move|e|p.update(|p|p.siret=input(e))/></label></div><div class="form-row"><label>"TVA"<input prop:value=move||p.get().vat_number on:input=move|e|p.update(|p|p.vat_number=input(e))/></label><label>"Immatriculation"<input prop:value=move||p.get().registration_number on:input=move|e|p.update(|p|p.registration_number=input(e))/></label></div><div class="form-row"><label>"IBAN"<input prop:value=move||p.get().iban on:input=move|e|p.update(|p|p.iban=input(e))/></label><label>"BIC / SWIFT"<input prop:value=move||p.get().bic_swift on:input=move|e|p.update(|p|p.bic_swift=input(e))/></label></div><div class="form-row"><label>"TVA"<select prop:value=move||if p.get().tax_mode==TaxMode::Exempt{"exempt"}else{"vat"} on:change=move|e|p.update(|p|p.tax_mode=if select(e)=="exempt"{TaxMode::Exempt}else{TaxMode::Vat})><option value="exempt">"Franchise / exonération"</option><option value="vat">"Assujetti"</option></select></label><label>"Taux par défaut (%)"<input type="number" step="0.01" prop:value=move||p.get().default_tax_rate_basis_points as f64/100.0 on:input=move|e|p.update(|p|p.default_tax_rate_basis_points=(input(e).parse::<f64>().unwrap_or(0.0)*100.0).round()as i32)/></label></div><label>"Mention TVA / franchise"<input prop:value=move||p.get().vat_exemption_text on:input=move|e|p.update(|p|p.vat_exemption_text=input(e))/></label><label>"Conditions de paiement"<input prop:value=move||p.get().payment_terms_text on:input=move|e|p.update(|p|p.payment_terms_text=input(e))/></label><label>"Pénalités"<input prop:value=move||p.get().late_penalty_text on:input=move|e|p.update(|p|p.late_penalty_text=input(e))/></label><div class="form-row"><label>"Indemnité (€)"<input prop:value=move||money_input(p.get().recovery_indemnity_cents) on:input=move|e|p.update(|p|p.recovery_indemnity_cents=cents(&input(e)))/></label><label>"Modèle par défaut"<select prop:value=move||format!("{:?}",p.get().default_invoice_template).to_lowercase() on:change=move|e|p.update(|p|p.default_invoice_template=match select(e).as_str(){"classic"=>InvoiceTemplate::Classic,"compact"=>InvoiceTemplate::Compact,_=>InvoiceTemplate::Modern})><option value="classic">"Classique"</option><option value="modern">"Moderne"</option><option value="compact">"Compact"</option></select></label></div><div class="form-row"><label>"Champ libre — libellé"<input prop:value=move||p.get().custom_fields.first().map(|f|f.label.clone()).unwrap_or_default() on:input=move|e|p.update(|p|{if p.custom_fields.is_empty(){p.custom_fields.push(CustomField::default())}p.custom_fields[0].label=input(e)})/></label><label>"Champ libre — valeur"<input prop:value=move||p.get().custom_fields.first().map(|f|f.value.clone()).unwrap_or_default() on:input=move|e|p.update(|p|{if p.custom_fields.is_empty(){p.custom_fields.push(CustomField::default())}p.custom_fields[0].value=input(e)})/></label></div><button class="primary-button" type="submit">"Enregistrer les réglages"</button></form></section>}
}

#[cfg(test)]
mod behavior_tests {
    use super::*;

    #[test]
    fn an_activity_already_present_in_the_invoice_cannot_be_imported_twice() {
        let data = AppData::demo();
        let entry = data.activities.first().expect("demo activity");

        assert!(activity_can_be_imported(entry, entry.client_id, None, &[]));
        assert!(!activity_can_be_imported(
            entry,
            entry.client_id,
            None,
            &[entry.id]
        ));
    }

    #[test]
    fn activity_unit_uses_only_a_matching_client_rate() {
        let data = AppData::demo();
        let daily_client = data.clients.first().expect("daily demo client");
        let hourly_client = data.clients.get(1).expect("hourly demo client");

        assert_eq!(
            client_rate_for_unit(&data, daily_client.id, BillingUnit::Day),
            Some(50_000)
        );
        assert_eq!(
            client_rate_for_unit(&data, daily_client.id, BillingUnit::Hour),
            None
        );
        assert_eq!(
            client_rate_for_unit(&data, hourly_client.id, BillingUnit::Hour),
            Some(8_000)
        );
    }
}

#[cfg(test)]
mod migration_tests {
    use super::*;

    #[test]
    fn v1_data_is_preserved_and_receives_v2_defaults() {
        let client_id = Uuid::new_v4();
        let activity_id = Uuid::new_v4();
        let invoice_id = Uuid::new_v4();
        let issue_date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let old = OldData {
            profile: OldProfile {
                owner_name: "Geoffrey".into(),
                business_name: "CODE 49 LLP".into(),
                email: "hello@example.test".into(),
                address: "1 rue du Test".into(),
                registration_number: "RCS TEST".into(),
                vat_number: "FR00123456789".into(),
                iban: "FR761234".into(),
                currency: "EUR".into(),
            },
            clients: vec![OldClient {
                id: client_id,
                name: "Contact".into(),
                company_name: "Client SAS".into(),
                billing_email: "billing@example.test".into(),
                address: "Paris".into(),
                country: "France".into(),
                vat_number: "FR00987654321".into(),
                currency: "EUR".into(),
                payment_terms_days: 30,
                invoice_reference: "PO-1".into(),
                rates: vec![Rate {
                    id: Uuid::new_v4(),
                    label: "TJM".into(),
                    unit: BillingUnit::Day,
                    amount_cents: 50_000,
                    is_default: true,
                }],
                archived: false,
            }],
            activities: vec![ActivityEntry {
                id: activity_id,
                date: issue_date,
                client_id,
                project_id: None,
                quantity: 1.0,
                unit: BillingUnit::Day,
                rate_cents: 50_000,
                currency: "EUR".into(),
                note: "Mission".into(),
                invoice_id: Some(invoice_id),
            }],
            invoices: vec![OldInvoice {
                id: invoice_id,
                number: "F2026-001".into(),
                client_id,
                issue_date,
                due_date: issue_date + Duration::days(30),
                period_start: issue_date,
                period_end: issue_date,
                amount_cents: 50_000,
                currency: "EUR".into(),
                status: InvoiceStatus::Paid,
                paid_at: Some(issue_date),
                source_activity_ids: vec![activity_id],
                note: "Mission".into(),
            }],
        };

        let migrated = migrate(old);
        assert_eq!(migrated.activities[0].id, activity_id);
        assert_eq!(migrated.invoices[0].items[0].unit_price_cents, 50_000);
        assert_eq!(
            migrated.invoices[0].items[0].source_activity_ids,
            vec![activity_id]
        );
        assert_eq!(migrated.invoices[0].customer.legal_name, "Client SAS");
        assert_eq!(migrated.clients[0].address.country_code, "FR");
        assert_eq!(
            migrated.profile.default_invoice_template,
            InvoiceTemplate::Modern
        );
    }
}
