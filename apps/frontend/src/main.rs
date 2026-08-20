use chrono::{Datelike, Duration, Local, NaiveDate};
use gloo_storage::{LocalStorage, Storage};
use leptos::{ev, prelude::*};
use simple_free_domain::{
    ActivityEntry, AppData, BillingUnit, Client, Invoice, InvoiceStatus, Rate, format_money,
};
use uuid::Uuid;
use wasm_bindgen::JsCast;

const DATA_KEY: &str = "simple-free:data:v1";
const THEME_KEY: &str = "simple-free:dark:v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Activity,
    Invoices,
    Clients,
    Settings,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Vue d’ensemble",
            Self::Activity => "Activité",
            Self::Invoices => "Factures",
            Self::Clients => "Clients",
            Self::Settings => "Réglages",
        }
    }
}

fn main() {
    leptos::mount::mount_to_body(App);
}

fn load_data() -> AppData {
    LocalStorage::get(DATA_KEY).unwrap_or_else(|_| AppData::demo())
}

fn parse_cents(input: &str) -> i64 {
    input
        .trim()
        .replace(' ', "")
        .replace(',', ".")
        .parse::<f64>()
        .map(|value| (value * 100.0).round() as i64)
        .unwrap_or_default()
}

fn input_value(event: ev::Event) -> String {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|input| input.value())
        .unwrap_or_default()
}

fn select_value(event: ev::Event) -> String {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlSelectElement>().ok())
        .map(|input| input.value())
        .unwrap_or_default()
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "Janvier",
        2 => "Février",
        3 => "Mars",
        4 => "Avril",
        5 => "Mai",
        6 => "Juin",
        7 => "Juillet",
        8 => "Août",
        9 => "Septembre",
        10 => "Octobre",
        11 => "Novembre",
        12 => "Décembre",
        _ => "",
    }
}

fn month_bounds(year: i32, month: u32) -> (NaiveDate, NaiveDate) {
    let start = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month");
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap()
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1).unwrap()
    };
    (start, next - Duration::days(1))
}

fn shift_month(month: NaiveDate, delta: i32) -> NaiveDate {
    let absolute = month.year() * 12 + month.month0() as i32 + delta;
    let year = absolute.div_euclid(12);
    let month = absolute.rem_euclid(12) as u32 + 1;
    NaiveDate::from_ymd_opt(year, month, 1).expect("valid shifted month")
}

fn short_month(month: u32) -> &'static str {
    match month {
        1 => "Jan.",
        2 => "Fév.",
        3 => "Mar.",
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

fn invoice_matches_filter(invoice: &Invoice, filter: &str) -> bool {
    match filter {
        "Brouillons" => invoice.status == InvoiceStatus::Draft,
        "Envoyées" => matches!(invoice.status, InvoiceStatus::Issued | InvoiceStatus::Sent),
        "Payées" => invoice.status == InvoiceStatus::Paid,
        _ => true,
    }
}

#[component]
fn App() -> impl IntoView {
    let data = RwSignal::new(load_data());
    let page = RwSignal::new(Page::Overview);
    let dark = RwSignal::new(LocalStorage::get(THEME_KEY).unwrap_or(false));
    let activity_date = RwSignal::new(None::<NaiveDate>);
    let client_drawer = RwSignal::new(false);
    let invoice_drawer = RwSignal::new(false);
    let selected_invoice = RwSignal::new(None::<Uuid>);
    let toast = RwSignal::new(None::<String>);

    Effect::new(move |_| {
        let _ = LocalStorage::set(DATA_KEY, data.get());
    });
    Effect::new(move |_| {
        let _ = LocalStorage::set(THEME_KEY, dark.get());
    });

    let add_activity = move || {
        activity_date.set(Some(Local::now().date_naive()));
        page.set(Page::Activity);
    };

    view! {
        <div class:dark=move || dark.get() class="app-root">
            <Sidebar page=page dark=dark />
            <main class="app-main">
                <Topbar page=page dark=dark />
                <div class="page-frame">
                    {move || match page.get() {
                        Page::Overview => view! {
                            <OverviewPage data=data on_add=add_activity />
                        }.into_any(),
                        Page::Activity => view! {
                            <ActivityPage
                                data=data
                                selected_date=activity_date
                                selected_invoice=selected_invoice
                                page=page
                                toast=toast
                            />
                        }.into_any(),
                        Page::Invoices => view! {
                            <InvoicesPage
                                data=data
                                drawer=invoice_drawer
                                selected_invoice=selected_invoice
                            />
                        }.into_any(),
                        Page::Clients => view! {
                            <ClientsPage data=data drawer=client_drawer />
                        }.into_any(),
                        Page::Settings => view! {
                            <SettingsPage data=data dark=dark />
                        }.into_any(),
                    }}
                </div>
            </main>
            <button class="mobile-add" aria-label="Ajouter une activité" on:click=move |_| add_activity()>
                <Icon name="plus" />
            </button>
            <ActivityDrawer data=data selected_date=activity_date toast=toast />
            <ClientDrawer data=data open=client_drawer toast=toast />
            <InvoiceDrawer data=data open=invoice_drawer selected_invoice=selected_invoice />
            <InvoicePreview data=data selected_invoice=selected_invoice />
            <Show when=move || toast.get().is_some()>
                <div class="toast" role="status">
                    <Icon name="check" />
                    {move || toast.get().unwrap_or_default()}
                    <button aria-label="Fermer" on:click=move |_| toast.set(None)><Icon name="close" /></button>
                </div>
            </Show>
        </div>
    }
}

#[component]
fn Sidebar(page: RwSignal<Page>, dark: RwSignal<bool>) -> impl IntoView {
    let nav = [
        (Page::Overview, "home", "Vue d’ensemble"),
        (Page::Activity, "calendar", "Activité"),
        (Page::Invoices, "invoice", "Factures"),
        (Page::Clients, "user", "Clients"),
    ];
    view! {
        <aside class="sidebar">
            <div class="brand"><span>"S"</span><strong>"Simple Free"</strong></div>
            <nav aria-label="Navigation principale">
                {nav.into_iter().map(|(target, icon, label)| view! {
                    <button
                        class:active=move || page.get() == target
                        on:click=move |_| page.set(target)
                    >
                        <Icon name=icon /> <span>{label}</span>
                    </button>
                }).collect_view()}
            </nav>
            <div class="sidebar-bottom">
                <button class:active=move || page.get() == Page::Settings on:click=move |_| page.set(Page::Settings)>
                    <Icon name="settings" /> <span>"Réglages"</span>
                </button>
                <button class="profile-row" on:click=move |_| dark.update(|value| *value = !*value)>
                    <span class="avatar">"GG"</span>
                    <span class="profile-copy"><strong>"Geoffrey"</strong><small>"Micro-entrepreneur"</small></span>
                    <Icon name=move || if dark.get() { "sun" } else { "moon" } />
                </button>
            </div>
        </aside>
    }
}

#[component]
fn Topbar(page: RwSignal<Page>, dark: RwSignal<bool>) -> impl IntoView {
    view! {
        <header class="topbar">
            <div>
                <span class="mobile-brand">"Simple Free"</span>
                <span class="breadcrumb">{move || page.get().title()}</span>
            </div>
            <div class="topbar-actions">
                <span class="sync-state"><i></i>"Sauvegardé localement"</span>
                <button class="icon-button" aria-label="Changer de thème" on:click=move |_| dark.update(|value| *value = !*value)>
                    <Icon name=move || if dark.get() { "sun" } else { "moon" } />
                </button>
                <span class="avatar">"GG"</span>
            </div>
        </header>
    }
}

#[component]
fn OverviewPage<F>(data: RwSignal<AppData>, on_add: F) -> impl IntoView
where
    F: Fn() + Copy + Send + Sync + 'static,
{
    let period = RwSignal::new("Ce mois");
    let current = Local::now().date_naive();
    let current_month = NaiveDate::from_ymd_opt(current.year(), current.month(), 1).unwrap();
    let months = move || match period.get() {
        "3 mois" => 3,
        "6 mois" => 6,
        "1 an" => 12,
        _ => 1,
    };
    let totals = move || {
        let start = shift_month(current_month, 1 - months());
        let end = month_bounds(current_month.year(), current_month.month()).1;
        data.get().dashboard_totals_for_range(start, end)
    };
    let series = move || {
        let snapshot = data.get();
        (0..months())
            .map(|index| {
                let month = shift_month(current_month, index + 1 - months());
                let revenue = snapshot
                    .invoices
                    .iter()
                    .filter(|invoice| {
                        invoice.issue_date.year() == month.year()
                            && invoice.issue_date.month() == month.month()
                            && invoice.status != InvoiceStatus::Cancelled
                    })
                    .map(|invoice| invoice.amount_cents)
                    .sum::<i64>();
                let days = snapshot
                    .activities
                    .iter()
                    .filter(|entry| {
                        entry.date.year() == month.year()
                            && entry.date.month() == month.month()
                            && entry.unit == BillingUnit::Day
                    })
                    .map(|entry| entry.quantity)
                    .sum::<f64>();
                (short_month(month.month()), revenue, days)
            })
            .collect::<Vec<_>>()
    };
    view! {
        <section class="page overview-page">
            <div class="page-heading overview-heading">
                <div><h1>"Bonjour Geoffrey"</h1><p>"Voici où en est ton activité aujourd’hui."</p></div>
                <div class="segmented" role="group" aria-label="Période">
                    {[
                        "Ce mois", "3 mois", "6 mois", "1 an"
                    ].into_iter().map(|label| view! {
                        <button class:active=move || period.get() == label on:click=move |_| period.set(label)>{label}</button>
                    }).collect_view()}
                </div>
            </div>

            <div class="metrics-strip">
                <Metric icon="calendar" label="Jours travaillés" value=move || format!("{:.1}", totals().worked_day_hundredths as f64 / 100.0) suffix="jours" tone="mint" />
                <Metric icon="invoice" label="À facturer" value=move || format_money(totals().to_invoice_cents, "EUR") suffix="" tone="coral" />
                <Metric icon="wallet" label="À encaisser" value=move || format_money(totals().to_collect_cents, "EUR") suffix="" tone="mint" />
                <Metric icon="check" label="Encaissé" value=move || format_money(totals().paid_cents, "EUR") suffix="" tone="mint" />
            </div>

            <div class="chart-grid">
                <section class="chart-panel">
                    <div class="panel-title"><div><span class="legend mint"></span><strong>"Chiffre d’affaires"</strong></div><small>"HT"</small></div>
                    <div class="bar-chart" aria-label="Chiffre d’affaires mensuel">
                        {move || {
                            let values = series();
                            let max = values.iter().map(|(_, value, _)| *value).max().unwrap_or(1).max(1);
                            values.into_iter().map(|(label, value, _)| view! {
                                <div class="bar-slot"><span class="bar-value">{format_money(value, "EUR")}</span><i style=format!("height: {}%", (value * 88 / max).max(3))></i><small>{label}</small></div>
                            }).collect_view()
                        }}
                    </div>
                </section>
                <section class="chart-panel">
                    <div class="panel-title"><div><span class="legend coral"></span><strong>"Activité"</strong></div><small>"jours travaillés"</small></div>
                    <div class="line-chart" aria-label="Jours travaillés par mois">
                        {move || {
                            let values = series();
                            let max = values.iter().map(|(_, _, value)| *value).fold(1.0_f64, f64::max);
                            let count = values.len().max(1);
                            let points = values.iter().enumerate().map(|(index, (_, _, value))| {
                                let x = if count == 1 { 260.0 } else { 24.0 + index as f64 * 472.0 / (count - 1) as f64 };
                                let y = 150.0 - (*value / max * 112.0);
                                format!("{x:.1},{y:.1}")
                            }).collect::<Vec<_>>().join(" ");
                            view! { <>
                                <svg viewBox="0 0 520 180" preserveAspectRatio="none" role="img">
                                    <line x1="20" y1="145" x2="500" y2="145" />
                                    <line x1="20" y1="95" x2="500" y2="95" />
                                    <line x1="20" y1="45" x2="500" y2="45" />
                                    <polyline points=points />
                                    {values.iter().enumerate().map(|(index, (_, _, value))| {
                                        let x = if count == 1 { 260.0 } else { 24.0 + index as f64 * 472.0 / (count - 1) as f64 };
                                        let y = 150.0 - (*value / max * 112.0);
                                        view! { <circle cx=x cy=y r="5"><title>{format!("{value:.1} jours")}</title></circle> }
                                    }).collect_view()}
                                </svg>
                                <div class="chart-labels">{values.into_iter().map(|(label, _, _)| view! { <small>{label}</small> }).collect_view()}</div>
                            </> }
                        }}
                    </div>
                </section>
            </div>

            <section class="invoice-section">
                <div class="section-heading"><h2>"Dernières factures"</h2><button class="text-button">"Voir toutes" <Icon name="arrow" /></button></div>
                <InvoiceTable data=data limit=5 selected_invoice=None />
            </section>

            <button class="primary-button floating-primary" on:click=move |_| on_add()><Icon name="plus" />"Ajouter une activité"</button>
        </section>
    }
}

#[component]
fn Metric<V>(
    icon: &'static str,
    label: &'static str,
    value: V,
    suffix: &'static str,
    tone: &'static str,
) -> impl IntoView
where
    V: Fn() -> String + Copy + Send + Sync + 'static,
{
    view! {
        <div class="metric">
            <span class=format!("metric-icon {tone}")><Icon name=icon /></span>
            <div><small>{label}</small><strong>{move || value()} <em>{suffix}</em></strong></div>
        </div>
    }
}

#[component]
fn ActivityPage(
    data: RwSignal<AppData>,
    selected_date: RwSignal<Option<NaiveDate>>,
    selected_invoice: RwSignal<Option<Uuid>>,
    page: RwSignal<Page>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let today = Local::now().date_naive();
    let month = RwSignal::new(NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap());
    let cra_open = RwSignal::new(false);

    let change_month = move |delta: i32| {
        let current = month.get();
        let mut target_month = current.month() as i32 + delta;
        let mut year = current.year();
        if target_month < 1 {
            target_month = 12;
            year -= 1;
        }
        if target_month > 12 {
            target_month = 1;
            year += 1;
        }
        month.set(NaiveDate::from_ymd_opt(year, target_month as u32, 1).unwrap());
    };

    let generate_invoice = move |_| {
        let current = month.get();
        let (start, end) = month_bounds(current.year(), current.month());
        let snapshot = data.get();
        if snapshot.clients.is_empty() {
            toast.set(Some("Crée d’abord un client.".into()));
            return;
        }
        let batches = snapshot
            .clients
            .iter()
            .filter_map(|client| {
                let activity_ids = snapshot
                    .activities
                    .iter()
                    .filter(|entry| {
                        entry.client_id == client.id
                            && entry.date >= start
                            && entry.date <= end
                            && entry.invoice_id.is_none()
                    })
                    .map(|entry| entry.id)
                    .collect::<Vec<_>>();
                let amount = snapshot
                    .activities
                    .iter()
                    .filter(|entry| activity_ids.contains(&entry.id))
                    .map(ActivityEntry::amount_cents)
                    .sum::<i64>();
                (amount > 0).then(|| (client.clone(), activity_ids, amount))
            })
            .collect::<Vec<_>>();
        if batches.is_empty() {
            toast.set(Some(
                "Aucune activité non facturée sur cette période.".into(),
            ));
            return;
        }
        let issue_date = Local::now().date_naive();
        let generated = batches
            .into_iter()
            .enumerate()
            .map(|(index, (client, activity_ids, amount))| Invoice {
                id: Uuid::new_v4(),
                number: format!(
                    "F{}-{:03}",
                    issue_date.year(),
                    snapshot.invoices.len() + 21 + index
                ),
                client_id: client.id,
                issue_date,
                due_date: issue_date + Duration::days(client.payment_terms_days as i64),
                period_start: start,
                period_end: end,
                amount_cents: amount,
                currency: client.currency,
                status: InvoiceStatus::Draft,
                paid_at: None,
                source_activity_ids: activity_ids,
                note: format!(
                    "Prestations – {} {}",
                    month_name(current.month()),
                    current.year()
                ),
            })
            .collect::<Vec<_>>();
        let invoice_count = generated.len();
        let first_invoice_id = generated.first().map(|invoice| invoice.id);
        data.update(|state| {
            for invoice in generated.into_iter().rev() {
                state.invoices.insert(0, invoice);
            }
            for entry in &mut state.activities {
                if let Some(invoice) = state
                    .invoices
                    .iter()
                    .find(|invoice| invoice.source_activity_ids.contains(&entry.id))
                {
                    entry.invoice_id = Some(invoice.id);
                }
            }
        });
        selected_invoice.set(first_invoice_id);
        page.set(Page::Invoices);
        toast.set(Some(format!(
            "{} facture(s) créée(s) depuis le CRA.",
            invoice_count
        )));
    };

    view! {
        <section class="page activity-page">
            <div class="page-heading">
                <div><h1>"Activité"</h1><p>"Enregistre ton travail. Le CRA se construit tout seul."</p></div>
                <div class="heading-actions">
                    <button class="secondary-button" on:click=move |_| cra_open.set(true)><Icon name="invoice" />"Aperçu CRA"</button>
                    <button class="primary-button" on:click=move |_| selected_date.set(Some(Local::now().date_naive()))><Icon name="plus" />"Ajouter"</button>
                </div>
            </div>

            <div class="activity-layout">
                <section class="calendar-panel">
                    <div class="calendar-toolbar">
                        <div><button class="icon-button" on:click=move |_| change_month(-1)><Icon name="chevron-left" /></button><h2>{move || format!("{} {}", month_name(month.get().month()), month.get().year())}</h2><button class="icon-button" on:click=move |_| change_month(1)><Icon name="chevron-right" /></button></div>
                        <button class="secondary-button compact" on:click=move |_| {
                            let today = Local::now().date_naive();
                            month.set(NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap());
                        }>"Aujourd’hui"</button>
                    </div>
                    <CalendarGrid data=data month=month selected_date=selected_date />
                </section>
                <MonthSummary data=data month=month on_invoice=generate_invoice />
            </div>
            <CraPreview data=data month=month open=cra_open />
        </section>
    }
}

#[component]
fn CalendarGrid(
    data: RwSignal<AppData>,
    month: RwSignal<NaiveDate>,
    selected_date: RwSignal<Option<NaiveDate>>,
) -> impl IntoView {
    view! {
        <div class="calendar-grid">
            {[("Lun.", false), ("Mar.", false), ("Mer.", false), ("Jeu.", false), ("Ven.", false), ("Sam.", true), ("Dim.", true)].into_iter().map(|(label, weekend)| view! {
                <div class:weekend=weekend class="weekday">{label}</div>
            }).collect_view()}
            {move || {
                let first = month.get();
                let offset = first.weekday().num_days_from_monday() as i64;
                let grid_start = first - Duration::days(offset);
                (0..42).map(|index| {
                    let date = grid_start + Duration::days(index);
                    let in_month = date.month() == first.month();
                    let entries = data.get().activities.into_iter().filter(|entry| entry.date == date).collect::<Vec<_>>();
                    let total = entries.iter().map(|entry| entry.quantity).sum::<f64>();
                    let has_entries = !entries.is_empty();
                    let client_name = entries
                        .first()
                        .and_then(|entry| data.get().client(entry.client_id).map(|client| client.name.clone()))
                        .unwrap_or_default();
                    let is_today = date == Local::now().date_naive();
                    view! {
                        <button
                            class="day-cell"
                            class:outside=move || !in_month
                            class:today=is_today
                            class:worked=has_entries
                            on:click=move |_| selected_date.set(Some(date))
                        >
                            <span class="day-number">{date.day()}</span>
                            <Show when=move || has_entries>
                                <span class="day-activity"><i></i>{format!("{total:.1} j")}</span>
                                <small>{client_name.clone()}</small>
                            </Show>
                        </button>
                    }
                }).collect_view()
            }}
        </div>
    }
}

#[component]
fn MonthSummary<F>(
    data: RwSignal<AppData>,
    month: RwSignal<NaiveDate>,
    on_invoice: F,
) -> impl IntoView
where
    F: Fn(ev::MouseEvent) + Copy + Send + Sync + 'static,
{
    let totals = move || {
        data.get()
            .dashboard_totals_for_month(month.get().year(), month.get().month())
    };
    view! {
        <aside class="month-summary">
            <div><small>"Résumé du mois"</small><h3>{move || format!("{} {}", month_name(month.get().month()), month.get().year())}</h3></div>
            <dl>
                <div><dt>"Jours travaillés"</dt><dd>{move || format!("{:.1}", totals().worked_day_hundredths as f64 / 100.0)}</dd></div>
                <div><dt>"À facturer"</dt><dd class="coral-text">{move || format_money(totals().to_invoice_cents, "EUR")}</dd></div>
                <div><dt>"À encaisser"</dt><dd>{move || format_money(totals().to_collect_cents, "EUR")}</dd></div>
            </dl>
            <div class="workflow"><span class="done">"Activité"</span><i></i><span>"CRA"</span><i></i><span>"Facture"</span><i></i><span>"Paiement"</span></div>
            <button class="primary-button wide" on:click=on_invoice><Icon name="invoice" />"Générer la facture"</button>
            <p class="summary-note">"Les tarifs sont figés sur chaque activité : tes historiques ne changeront jamais."</p>
        </aside>
    }
}

#[component]
fn ActivityDrawer(
    data: RwSignal<AppData>,
    selected_date: RwSignal<Option<NaiveDate>>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let client_id = RwSignal::new(String::new());
    let quantity = RwSignal::new("1".to_string());
    let unit = RwSignal::new(BillingUnit::Day);
    let rate = RwSignal::new("500".to_string());
    let rate_id = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());

    Effect::new(move |_| {
        if selected_date.get().is_some()
            && let Some(client) = data.get().clients.first()
        {
            client_id.set(client.id.to_string());
            if let Some(default_rate) = client.default_rate() {
                rate_id.set(default_rate.id.to_string());
                unit.set(default_rate.unit);
                rate.set(format!("{:.0}", default_rate.amount_cents as f64 / 100.0));
            }
        }
    });

    let save = move |event: ev::SubmitEvent| {
        event.prevent_default();
        let Some(date) = selected_date.get() else {
            return;
        };
        let Ok(client_uuid) = Uuid::parse_str(&client_id.get()) else {
            toast.set(Some("Sélectionne un client.".into()));
            return;
        };
        let parsed_quantity = quantity
            .get()
            .replace(',', ".")
            .parse::<f64>()
            .unwrap_or(0.0);
        if parsed_quantity <= 0.0 || parse_cents(&rate.get()) <= 0 {
            toast.set(Some(
                "La quantité et le tarif doivent être positifs.".into(),
            ));
            return;
        }
        let currency = data
            .get()
            .client(client_uuid)
            .map(|client| client.currency.clone())
            .unwrap_or_else(|| "EUR".into());
        data.update(|state| {
            state.activities.push(ActivityEntry {
                id: Uuid::new_v4(),
                date,
                client_id: client_uuid,
                quantity: parsed_quantity,
                unit: unit.get(),
                rate_cents: parse_cents(&rate.get()),
                currency,
                note: note.get(),
                invoice_id: None,
            })
        });
        selected_date.set(None);
        note.set(String::new());
        toast.set(Some("Activité enregistrée.".into()));
    };

    view! {
        <Show when=move || selected_date.get().is_some()>
            <div class="scrim" on:click=move |_| selected_date.set(None)></div>
            <aside class="drawer" aria-label="Ajouter une activité">
                <div class="drawer-header"><div><small>"Nouvelle activité"</small><h2>{move || selected_date.get().map(|date| format!("{} {} {}", date.day(), month_name(date.month()).to_lowercase(), date.year())).unwrap_or_default()}</h2></div><button class="icon-button" on:click=move |_| selected_date.set(None)><Icon name="close" /></button></div>
                <form on:submit=save>
                    <label>"Client"<select on:change=move |event| {
                        let value = select_value(event);
                        client_id.set(value.clone());
                        if let Ok(uuid) = Uuid::parse_str(&value)
                            && let Some(default_rate) = data.get().client(uuid).and_then(Client::default_rate)
                        {
                            rate_id.set(default_rate.id.to_string());
                            unit.set(default_rate.unit);
                            rate.set(format!("{:.0}", default_rate.amount_cents as f64 / 100.0));
                        }
                    }>
                        {move || data.get().clients.into_iter().filter(|client| !client.archived).map(|client| view! { <option value=client.id.to_string() selected=move || client_id.get() == client.id.to_string()>{client.name}</option> }).collect_view()}
                    </select></label>
                    <label>"Tarif enregistré"<select on:change=move |event| {
                        let value = select_value(event);
                        rate_id.set(value.clone());
                        if let Ok(rate_uuid) = Uuid::parse_str(&value)
                            && let Ok(client_uuid) = Uuid::parse_str(&client_id.get())
                            && let Some(saved_rate) = data.get().client(client_uuid).and_then(|client| client.rates.iter().find(|item| item.id == rate_uuid))
                        {
                            unit.set(saved_rate.unit);
                            rate.set(format!("{:.0}", saved_rate.amount_cents as f64 / 100.0));
                        }
                    }>
                        {move || {
                            let (rates, currency) = Uuid::parse_str(&client_id.get()).ok().and_then(|uuid| data.get().client(uuid).map(|client| (client.rates.clone(), client.currency.clone()))).unwrap_or_default();
                            rates.into_iter().map(|saved_rate| {
                            let id = saved_rate.id;
                            let label = format!("{} — {} / {}", saved_rate.label, format_money(saved_rate.amount_cents, &currency), saved_rate.unit.label());
                            view! { <option value=id.to_string() selected=move || rate_id.get() == id.to_string()>{label}</option> }
                            }).collect_view()
                        }}
                    </select></label>
                    <div class="form-row">
                        <label>"Quantité"<input type="number" min="0.25" step="0.25" prop:value=move || quantity.get() on:input=move |event| quantity.set(input_value(event)) /></label>
                        <label>"Unité"<select on:change=move |event| unit.set(if select_value(event) == "hour" { BillingUnit::Hour } else { BillingUnit::Day })>
                            <option value="day" selected=move || unit.get() == BillingUnit::Day>"jour"</option>
                            <option value="hour" selected=move || unit.get() == BillingUnit::Hour>"heure"</option>
                        </select></label>
                    </div>
                    <label>"Tarif"<div class="money-input"><input type="text" inputmode="decimal" prop:value=move || rate.get() on:input=move |event| rate.set(input_value(event)) /><span>"€"</span></div></label>
                    <label>"Note"<textarea rows="5" placeholder="Ex. Atelier produit" prop:value=move || note.get() on:input=move |event| note.set(event_target_value(&event))></textarea></label>
                    <div class="drawer-total"><span>"Montant"</span><strong>{move || format_money((quantity.get().replace(',', ".").parse::<f64>().unwrap_or(0.0) * parse_cents(&rate.get()) as f64).round() as i64, "EUR")}</strong></div>
                    <button class="primary-button wide" type="submit">"Enregistrer"</button>
                </form>
            </aside>
        </Show>
    }
}

#[component]
fn CraPreview(
    data: RwSignal<AppData>,
    month: RwSignal<NaiveDate>,
    open: RwSignal<bool>,
) -> impl IntoView {
    let print = move |_| {
        if let Some(window) = web_sys::window() {
            let _ = window.print();
        }
    };
    let export_csv = move |_| {
        let current = month.get();
        let rows = data
            .get()
            .activities
            .into_iter()
            .filter(|entry| {
                entry.date.year() == current.year() && entry.date.month() == current.month()
            })
            .map(|entry| {
                let client = data
                    .get()
                    .client(entry.client_id)
                    .map(|client| client.name.clone())
                    .unwrap_or_default();
                format!(
                    "{};{};{};{};{};{}",
                    entry.date,
                    client,
                    entry.quantity,
                    entry.unit.label(),
                    entry.rate_cents as f64 / 100.0,
                    entry.note
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let csv = format!("Date;Client;Quantité;Unité;Tarif;Note\n{rows}");
        let encoded = js_sys::encode_uri_component(&csv)
            .as_string()
            .unwrap_or_default();
        if let Some(window) = web_sys::window() {
            let _ = window.open_with_url(&format!("data:text/csv;charset=utf-8,{encoded}"));
        }
    };
    view! {
        <Show when=move || open.get()>
            <div class="modal-scrim" on:click=move |_| open.set(false)></div>
            <section class="modal cra-modal">
                <div class="modal-header no-print"><div><small>"Compte rendu d’activité"</small><h2>{move || format!("{} {}", month_name(month.get().month()), month.get().year())}</h2></div><button class="icon-button" on:click=move |_| open.set(false)><Icon name="close" /></button></div>
                <div class="printable cra-document">
                    <div class="document-brand"><strong>"Simple Free"</strong><span>{move || data.get().profile.business_name}</span></div>
                    <h1>"Compte rendu d’activité"</h1><p>{move || format!("Période : {} {}", month_name(month.get().month()), month.get().year())}</p>
                    <table><thead><tr><th>"Date"</th><th>"Client"</th><th>"Quantité"</th><th>"Tarif"</th><th>"Montant"</th></tr></thead>
                    <tbody>{move || data.get().activities.into_iter().filter(|entry| entry.date.year() == month.get().year() && entry.date.month() == month.get().month()).map(|entry| {
                        let client = data.get().client(entry.client_id).map(|client| client.name.clone()).unwrap_or_default();
                        view! { <tr><td>{entry.date.format("%d/%m/%Y").to_string()}</td><td>{client}</td><td>{format!("{} {}", entry.quantity, entry.unit.label())}</td><td>{format_money(entry.rate_cents, &entry.currency)}</td><td>{format_money(entry.amount_cents(), &entry.currency)}</td></tr> }
                    }).collect_view()}</tbody></table>
                    <div class="document-total"><span>"Total à facturer"</span><strong>{move || format_money(data.get().dashboard_totals_for_month(month.get().year(), month.get().month()).to_invoice_cents, "EUR")}</strong></div>
                </div>
                <div class="modal-actions no-print"><button class="secondary-button" on:click=export_csv><Icon name="download" />"Exporter CSV"</button><button class="primary-button" on:click=print><Icon name="invoice" />"Imprimer / PDF"</button></div>
            </section>
        </Show>
    }
}

#[component]
fn InvoicesPage(
    data: RwSignal<AppData>,
    drawer: RwSignal<bool>,
    selected_invoice: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let filter = RwSignal::new("Toutes");
    view! {
        <section class="page invoices-page">
            <div class="page-heading"><div><h1>"Factures"</h1><p>"Suis ce qui est à envoyer, à encaisser et déjà payé."</p></div><button class="primary-button" on:click=move |_| drawer.set(true)><Icon name="plus" />"Ajouter une facture"</button></div>
            <div class="invoice-summary-row">
                <div><small>"Total facturé"</small><strong>{move || format_money(data.get().invoices.iter().filter(|invoice| invoice.status != InvoiceStatus::Cancelled).map(|invoice| invoice.amount_cents).sum(), "EUR")}</strong></div>
                <div><small>"À encaisser"</small><strong>{move || format_money(data.get().invoices.iter().filter(|invoice| matches!(invoice.status, InvoiceStatus::Sent | InvoiceStatus::Issued | InvoiceStatus::Overdue)).map(|invoice| invoice.amount_cents).sum(), "EUR")}</strong></div>
                <div><small>"En retard"</small><strong class="coral-text">{move || format_money(data.get().invoices.iter().filter(|invoice| invoice.status == InvoiceStatus::Overdue).map(|invoice| invoice.amount_cents).sum(), "EUR")}</strong></div>
            </div>
            <div class="table-toolbar"><div class="segmented">{["Toutes", "Brouillons", "Envoyées", "Payées"].into_iter().map(|label| view! { <button class:active=move || filter.get() == label on:click=move |_| filter.set(label)>{label}</button> }).collect_view()}</div><span>{move || format!("{} facture(s)", data.get().invoices.iter().filter(|invoice| invoice_matches_filter(invoice, filter.get())).count())}</span></div>
            <InvoiceTable data=data limit=100 selected_invoice=Some(selected_invoice) filter=filter />
        </section>
    }
}

#[component]
fn InvoiceTable(
    data: RwSignal<AppData>,
    limit: usize,
    selected_invoice: Option<RwSignal<Option<Uuid>>>,
    #[prop(optional)] filter: Option<RwSignal<&'static str>>,
) -> impl IntoView {
    view! {
        <div class="table-shell"><table class="data-table"><thead><tr><th>"N° facture"</th><th>"Client"</th><th>"Date"</th><th>"Échéance"</th><th>"Montant HT"</th><th>"Statut"</th><th></th></tr></thead>
        <tbody>{move || data.get().invoices.into_iter().filter(|invoice| filter.is_none_or(|signal| invoice_matches_filter(invoice, signal.get()))).take(limit).map(|invoice| {
            let invoice_id = invoice.id;
            let client = data.get().client(invoice.client_id).map(|client| client.name.clone()).unwrap_or_else(|| "Client supprimé".into());
            view! { <tr on:click=move |_| if let Some(signal) = selected_invoice { signal.set(Some(invoice_id)); }><td><strong>{invoice.number}</strong></td><td>{client}</td><td>{invoice.issue_date.format("%d/%m/%Y").to_string()}</td><td>{invoice.due_date.format("%d/%m/%Y").to_string()}</td><td>{format_money(invoice.amount_cents, &invoice.currency)}</td><td><span class=format!("status {}", invoice.status.css_class())>{invoice.status.label()}</span></td><td><button class="icon-button mini"><Icon name="arrow" /></button></td></tr> }
        }).collect_view()}</tbody></table></div>
    }
}

#[component]
fn InvoiceDrawer(
    data: RwSignal<AppData>,
    open: RwSignal<bool>,
    selected_invoice: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let client_id = RwSignal::new(String::new());
    let issue_date = RwSignal::new(Local::now().date_naive().format("%Y-%m-%d").to_string());
    let amount = RwSignal::new(String::new());
    let status = RwSignal::new(InvoiceStatus::Draft);
    Effect::new(move |_| {
        if open.get()
            && client_id.get().is_empty()
            && let Some(client) = data.get().clients.first()
        {
            client_id.set(client.id.to_string());
        }
    });
    let save = move |event: ev::SubmitEvent| {
        event.prevent_default();
        let Ok(client) = Uuid::parse_str(&client_id.get()) else {
            return;
        };
        let Ok(date) = NaiveDate::parse_from_str(&issue_date.get(), "%Y-%m-%d") else {
            return;
        };
        let terms = data
            .get()
            .client(client)
            .map(|value| value.payment_terms_days)
            .unwrap_or(30);
        let invoice = Invoice {
            id: Uuid::new_v4(),
            number: format!("F{}-{:03}", date.year(), data.get().invoices.len() + 21),
            client_id: client,
            issue_date: date,
            due_date: date + Duration::days(terms as i64),
            period_start: NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap(),
            period_end: month_bounds(date.year(), date.month()).1,
            amount_cents: parse_cents(&amount.get()),
            currency: "EUR".into(),
            status: status.get(),
            paid_at: if status.get() == InvoiceStatus::Paid {
                Some(date)
            } else {
                None
            },
            source_activity_ids: vec![],
            note: "Facture ajoutée manuellement".into(),
        };
        let id = invoice.id;
        data.update(|state| state.invoices.insert(0, invoice));
        open.set(false);
        selected_invoice.set(Some(id));
        amount.set(String::new());
    };
    view! { <Show when=move || open.get()><div class="scrim" on:click=move |_| open.set(false)></div><aside class="drawer"><div class="drawer-header"><div><small>"Historique ou nouvelle facture"</small><h2>"Ajouter une facture"</h2></div><button class="icon-button" on:click=move |_| open.set(false)><Icon name="close" /></button></div><form on:submit=save>
        <label>"Client"<select on:change=move |event| client_id.set(select_value(event))>{move || data.get().clients.into_iter().map(|client| view! { <option value=client.id.to_string()>{client.name}</option> }).collect_view()}</select></label>
        <label>"Date d’émission"<input type="date" prop:value=move || issue_date.get() on:input=move |event| issue_date.set(input_value(event)) /></label>
        <label>"Montant HT"<div class="money-input"><input inputmode="decimal" prop:value=move || amount.get() on:input=move |event| amount.set(input_value(event)) /><span>"€"</span></div></label>
        <label>"Statut"<select on:change=move |event| status.set(match select_value(event).as_str() { "sent" => InvoiceStatus::Sent, "paid" => InvoiceStatus::Paid, "overdue" => InvoiceStatus::Overdue, _ => InvoiceStatus::Draft })><option value="draft">"Brouillon"</option><option value="sent">"Envoyée"</option><option value="paid">"Payée"</option><option value="overdue">"En retard"</option></select></label>
        <button class="primary-button wide" type="submit">"Enregistrer la facture"</button>
    </form></aside></Show> }
}

#[component]
fn InvoicePreview(
    data: RwSignal<AppData>,
    selected_invoice: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let print = move |_| {
        if let Some(window) = web_sys::window() {
            let _ = window.print();
        }
    };
    view! { <Show when=move || selected_invoice.get().is_some()><div class="modal-scrim" on:click=move |_| selected_invoice.set(None)></div><section class="modal invoice-modal">
        <div class="modal-header no-print"><div><small>"Facture"</small><h2>{move || selected_invoice.get().and_then(|id| data.get().invoices.into_iter().find(|invoice| invoice.id == id)).map(|invoice| invoice.number).unwrap_or_default()}</h2></div><button class="icon-button" on:click=move |_| selected_invoice.set(None)><Icon name="close" /></button></div>
        {move || selected_invoice.get().and_then(|id| data.get().invoices.into_iter().find(|invoice| invoice.id == id)).map(|invoice| {
            let client = data.get().client(invoice.client_id).cloned(); let profile = data.get().profile;
            view! { <div class="printable invoice-document"><div class="invoice-top"><div><strong>"Simple Free"</strong><p>{profile.business_name}<br/>{profile.address}<br/>{profile.email}</p></div><div><span>"FACTURE"</span><h1>{invoice.number.clone()}</h1></div></div><div class="invoice-parties"><div><small>"FACTURÉ À"</small><strong>{client.as_ref().map(|c| c.company_name.clone()).unwrap_or_default()}</strong><p>{client.as_ref().map(|c| c.address.clone()).unwrap_or_default()}<br/>{client.as_ref().map(|c| c.billing_email.clone()).unwrap_or_default()}</p></div><dl><dt>"Émise le"</dt><dd>{invoice.issue_date.format("%d/%m/%Y").to_string()}</dd><dt>"Échéance"</dt><dd>{invoice.due_date.format("%d/%m/%Y").to_string()}</dd></dl></div><table><thead><tr><th>"Description"</th><th>"Période"</th><th>"Montant HT"</th></tr></thead><tbody><tr><td>{invoice.note.clone()}</td><td>{format!("{} – {}", invoice.period_start.format("%d/%m"), invoice.period_end.format("%d/%m/%Y"))}</td><td>{format_money(invoice.amount_cents, &invoice.currency)}</td></tr></tbody></table><div class="invoice-total"><span>"Total à payer"</span><strong>{format_money(invoice.amount_cents, &invoice.currency)}</strong></div><p class="invoice-foot">"Merci pour votre confiance. Paiement par virement selon les coordonnées indiquées au contrat."</p></div> }
        })}
        <div class="modal-actions no-print"><button class="secondary-button" on:click=move |_| selected_invoice.set(None)>"Fermer"</button><button class="primary-button" on:click=print><Icon name="invoice" />"Imprimer / PDF"</button></div>
    </section></Show> }
}

#[component]
fn ClientsPage(data: RwSignal<AppData>, drawer: RwSignal<bool>) -> impl IntoView {
    view! { <section class="page clients-page"><div class="page-heading"><div><h1>"Clients"</h1><p>"Coordonnées, conditions de paiement et tarifs au même endroit."</p></div><button class="primary-button" on:click=move |_| drawer.set(true)><Icon name="plus" />"Nouveau client"</button></div>
        <div class="client-list">{move || data.get().clients.into_iter().map(|client| { let id = client.id; let default_rate = client.default_rate().cloned(); let rate_count = client.rates.len(); view! { <article class="client-row"><span class="client-monogram">{client.name.chars().take(2).collect::<String>().to_uppercase()}</span><div class="client-main"><h3>{client.name}</h3><p>{client.company_name}</p></div><div><small>{format!("{} tarif(s) enregistré(s)", rate_count)}</small><strong>{default_rate.as_ref().map(|rate| format!("{} / {}", format_money(rate.amount_cents, &client.currency), rate.unit.label())).unwrap_or_else(|| "—".into())}</strong></div><div><small>"Paiement"</small><strong>{format!("{} jours", client.payment_terms_days)}</strong></div><div><small>"Contact"</small><strong>{client.billing_email}</strong></div><button class="icon-button" aria-label="Archiver" on:click=move |_| data.update(|state| if let Some(item) = state.clients.iter_mut().find(|item| item.id == id) { item.archived = !item.archived; })><Icon name="archive" /></button></article> } }).collect_view()}</div>
    </section> }
}

#[component]
fn ClientDrawer(
    data: RwSignal<AppData>,
    open: RwSignal<bool>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let name = RwSignal::new(String::new());
    let company = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let rate = RwSignal::new("500".to_string());
    let unit = RwSignal::new(BillingUnit::Day);
    let extra_rate_enabled = RwSignal::new(false);
    let extra_label = RwSignal::new("Tarif secondaire".to_string());
    let extra_rate = RwSignal::new(String::new());
    let extra_unit = RwSignal::new(BillingUnit::Hour);
    let terms = RwSignal::new("30".to_string());
    let save = move |event: ev::SubmitEvent| {
        event.prevent_default();
        if name.get().trim().is_empty() {
            return;
        }
        let mut rates = vec![Rate {
            id: Uuid::new_v4(),
            label: if unit.get() == BillingUnit::Day {
                "TJM principal".into()
            } else {
                "Taux horaire principal".into()
            },
            unit: unit.get(),
            amount_cents: parse_cents(&rate.get()),
            is_default: true,
        }];
        if extra_rate_enabled.get() && parse_cents(&extra_rate.get()) > 0 {
            rates.push(Rate {
                id: Uuid::new_v4(),
                label: extra_label.get(),
                unit: extra_unit.get(),
                amount_cents: parse_cents(&extra_rate.get()),
                is_default: false,
            });
        }
        let client = Client {
            id: Uuid::new_v4(),
            name: name.get(),
            company_name: if company.get().is_empty() {
                name.get()
            } else {
                company.get()
            },
            billing_email: email.get(),
            address: String::new(),
            country: "France".into(),
            vat_number: String::new(),
            currency: "EUR".into(),
            payment_terms_days: terms.get().parse().unwrap_or(30),
            invoice_reference: String::new(),
            rates,
            archived: false,
        };
        data.update(|state| state.clients.push(client));
        name.set(String::new());
        company.set(String::new());
        email.set(String::new());
        extra_rate_enabled.set(false);
        extra_rate.set(String::new());
        open.set(false);
        toast.set(Some("Client créé.".into()));
    };
    view! { <Show when=move || open.get()><div class="scrim" on:click=move |_| open.set(false)></div><aside class="drawer"><div class="drawer-header"><div><small>"Configuration"</small><h2>"Nouveau client"</h2></div><button class="icon-button" on:click=move |_| open.set(false)><Icon name="close" /></button></div><form on:submit=save>
        <label>"Nom court"<input placeholder="Ex. Mendo" prop:value=move || name.get() on:input=move |event| name.set(input_value(event)) /></label><label>"Raison sociale"<input placeholder="Ex. Mendo SAS" prop:value=move || company.get() on:input=move |event| company.set(input_value(event)) /></label><label>"Email de facturation"<input type="email" placeholder="facturation@client.fr" prop:value=move || email.get() on:input=move |event| email.set(input_value(event)) /></label>
        <div class="form-row"><label>"Tarif par défaut"<div class="money-input"><input inputmode="decimal" prop:value=move || rate.get() on:input=move |event| rate.set(input_value(event)) /><span>"€"</span></div></label><label>"Unité"<select on:change=move |event| unit.set(if select_value(event) == "hour" { BillingUnit::Hour } else { BillingUnit::Day })><option value="day">"jour"</option><option value="hour">"heure"</option></select></label></div>
        <button class="secondary-button wide" type="button" on:click=move |_| extra_rate_enabled.update(|value| *value = !*value)>{move || if extra_rate_enabled.get() { "Retirer le tarif complémentaire" } else { "+ Ajouter un autre tarif" }}</button>
        <Show when=move || extra_rate_enabled.get()><div class="extra-rate-fields"><label>"Nom du tarif"<input prop:value=move || extra_label.get() on:input=move |event| extra_label.set(input_value(event)) /></label><div class="form-row"><label>"Montant"<div class="money-input"><input inputmode="decimal" placeholder="Ex. 80" prop:value=move || extra_rate.get() on:input=move |event| extra_rate.set(input_value(event)) /><span>"€"</span></div></label><label>"Unité"<select on:change=move |event| extra_unit.set(if select_value(event) == "day" { BillingUnit::Day } else { BillingUnit::Hour })><option value="hour">"heure"</option><option value="day">"jour"</option></select></label></div></div></Show>
        <label>"Délai de paiement"<div class="suffix-input"><input type="number" min="0" prop:value=move || terms.get() on:input=move |event| terms.set(input_value(event)) /><span>"jours"</span></div></label><p class="form-help">"Chaque activité conserve le tarif réellement utilisé : modifier tes tarifs plus tard ne changera jamais tes historiques."</p><button class="primary-button wide" type="submit">"Créer le client"</button>
    </form></aside></Show> }
}

#[component]
fn SettingsPage(data: RwSignal<AppData>, dark: RwSignal<bool>) -> impl IntoView {
    let update_profile = move |field: &'static str, value: String| {
        data.update(|state| match field {
            "business" => state.profile.business_name = value,
            "owner" => state.profile.owner_name = value,
            "email" => state.profile.email = value,
            "address" => state.profile.address = value,
            "registration" => state.profile.registration_number = value,
            "vat" => state.profile.vat_number = value,
            "iban" => state.profile.iban = value,
            _ => {}
        })
    };
    view! { <section class="page settings-page"><div class="page-heading"><div><h1>"Réglages"</h1><p>"Ces informations alimentent automatiquement tes factures."</p></div></div><div class="settings-layout"><section class="settings-section"><h2>"Mon entreprise"</h2><p>"Informations légales et de paiement"</p><div class="settings-form"><label>"Nom"<input prop:value=move || data.get().profile.owner_name on:input=move |event| update_profile("owner", input_value(event)) /></label><label>"Entreprise"<input prop:value=move || data.get().profile.business_name on:input=move |event| update_profile("business", input_value(event)) /></label><label>"Email"<input type="email" prop:value=move || data.get().profile.email on:input=move |event| update_profile("email", input_value(event)) /></label><label class="wide-field">"Adresse"<input prop:value=move || data.get().profile.address on:input=move |event| update_profile("address", input_value(event)) /></label><label>"N° d’immatriculation"<input prop:value=move || data.get().profile.registration_number on:input=move |event| update_profile("registration", input_value(event)) /></label><label>"N° TVA"<input prop:value=move || data.get().profile.vat_number on:input=move |event| update_profile("vat", input_value(event)) /></label><label class="wide-field">"IBAN"<input prop:value=move || data.get().profile.iban on:input=move |event| update_profile("iban", input_value(event)) /></label></div></section><section class="settings-section compact-settings"><h2>"Apparence"</h2><button class="theme-choice" class:active=move || !dark.get() on:click=move |_| dark.set(false)><span class="theme-preview light-preview"></span><strong>"Clair"</strong></button><button class="theme-choice" class:active=move || dark.get() on:click=move |_| dark.set(true)><span class="theme-preview dark-preview"></span><strong>"Sombre"</strong></button><hr/><h2>"Données locales"</h2><p>"Tes données restent sur cet appareil jusqu’à l’activation de Supabase."</p><button class="danger-button" on:click=move |_| data.set(AppData::empty())>"Réinitialiser les données"</button></section></div></section> }
}

#[component]
fn Icon(#[prop(into)] name: Signal<&'static str>) -> impl IntoView {
    view! { <svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        {move || match name.get() {
            "home" => view! { <><path d="M3 10.5 12 3l9 7.5"/><path d="M5.5 9.5V21h13V9.5M9.5 21v-7h5v7"/></> }.into_any(),
            "calendar" => view! { <><rect x="3" y="5" width="18" height="16" rx="2"/><path d="M16 3v4M8 3v4M3 10h18"/></> }.into_any(),
            "invoice" => view! { <><path d="M6 3h9l4 4v14H6z"/><path d="M14 3v5h5M9 13h6M9 17h6"/></> }.into_any(),
            "user" => view! { <><circle cx="12" cy="8" r="4"/><path d="M4.5 21a7.5 7.5 0 0 1 15 0"/></> }.into_any(),
            "settings" => view! { <><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1-2.8 2.8-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.6v.2h-4V21a1.7 1.7 0 0 0-1-1.6 1.7 1.7 0 0 0-1.9.3l-.1.1L4.2 17l.1-.1a1.7 1.7 0 0 0 .3-1.9A1.7 1.7 0 0 0 3 14H2.8v-4H3a1.7 1.7 0 0 0 1.6-1 1.7 1.7 0 0 0-.3-1.9L4.2 7 7 4.2l.1.1a1.7 1.7 0 0 0 1.9.3A1.7 1.7 0 0 0 10 3V2.8h4V3a1.7 1.7 0 0 0 1 1.6 1.7 1.7 0 0 0 1.9-.3l.1-.1L19.8 7l-.1.1a1.7 1.7 0 0 0-.3 1.9 1.7 1.7 0 0 0 1.6 1h.2v4H21a1.7 1.7 0 0 0-1.6 1Z"/></> }.into_any(),
            "plus" => view! { <><path d="M12 5v14M5 12h14"/></> }.into_any(),
            "moon" => view! { <path d="M20.5 14.5A8.5 8.5 0 0 1 9.5 3.5a8.5 8.5 0 1 0 11 11Z"/> }.into_any(),
            "sun" => view! { <><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></> }.into_any(),
            "wallet" => view! { <><path d="M4 6h15a2 2 0 0 1 2 2v11H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h13"/><path d="M16 11h5v4h-5a2 2 0 0 1 0-4Z"/></> }.into_any(),
            "check" => view! { <><circle cx="12" cy="12" r="9"/><path d="m8 12 2.5 2.5L16 9"/></> }.into_any(),
            "arrow" => view! { <><path d="M5 12h14M14 7l5 5-5 5"/></> }.into_any(),
            "chevron-left" => view! { <path d="m15 18-6-6 6-6"/> }.into_any(),
            "chevron-right" => view! { <path d="m9 18 6-6-6-6"/> }.into_any(),
            "close" => view! { <><path d="m6 6 12 12M18 6 6 18"/></> }.into_any(),
            "download" => view! { <><path d="M12 3v12M7 10l5 5 5-5M5 21h14"/></> }.into_any(),
            "archive" => view! { <><path d="M4 7h16v14H4zM3 3h18v4H3zM9 11h6"/></> }.into_any(),
            _ => view! { <circle cx="12" cy="12" r="9"/> }.into_any(),
        }}
    </svg> }
}
