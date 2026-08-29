use chrono::{Local, Utc};
use leptos::{ev, prelude::*};
use simple_free_domain::{AppData, InvoiceUnit, ProjectStatus, QuoteStatus, format_money};
use uuid::Uuid;
use wasm_bindgen::JsCast;

fn input(event: ev::Event) -> String {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|input| input.value())
        .unwrap_or_default()
}

fn textarea(event: ev::Event) -> String {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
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

fn cents(value: &str) -> i64 {
    (value
        .trim()
        .replace(' ', "")
        .replace(',', ".")
        .parse::<f64>()
        .unwrap_or(0.0)
        * 100.0)
        .round() as i64
}

fn ask_note(message: &str, fallback: &str) -> Option<String> {
    web_sys::window()
        .and_then(|window| {
            window
                .prompt_with_message_and_default(message, fallback)
                .ok()
                .flatten()
        })
        .map(|value| value.trim().to_string())
}

#[component]
pub fn ProjectsPage(data: RwSignal<AppData>, notice: RwSignal<Option<String>>) -> impl IntoView {
    let creating = RwSignal::new(false);
    let first_client = data
        .get_untracked()
        .clients
        .iter()
        .find(|client| !client.archived)
        .map(|client| client.id)
        .unwrap_or(Uuid::nil());
    let client_id = RwSignal::new(first_client);
    let name = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let budget = RwSignal::new(String::new());
    let notes = RwSignal::new(String::new());

    view! {
        <section class="page productivity-page">
            <div class="page-heading">
                <div><h1>"Projets & minuteur"</h1><p>"Relie le temps, le budget et la facturation au même projet."</p></div>
                <button class="primary-button" on:click=move |_| creating.update(|value| *value = !*value)>"+ Nouveau projet"</button>
            </div>

            {move || data.get().running_timer.map(|timer| {
                let project_name = data
                    .get()
                    .projects
                    .iter()
                    .find(|project| project.id == timer.project_id)
                    .map(|project| project.name.clone())
                    .unwrap_or_else(|| "Projet".into());
                view! {
                    <div class="timer-banner">
                        <span class="timer-pulse"></span>
                        <div><small>"Minuteur en cours"</small><strong>{project_name}</strong><span>{format!("Depuis {} · {}", timer.started_at.format("%H:%M"), timer.note)}</span></div>
                        <button class="primary-button" on:click=move |_| {
                            match data.try_update(|state| state.stop_timer(Utc::now())) {
                                Some(Ok(_)) => notice.set(Some("Temps ajouté à l’activité par tranche de 30 minutes.".into())),
                                Some(Err(error)) => notice.set(Some(error)),
                                None => notice.set(Some("Arrêt du minuteur impossible.".into())),
                            }
                        }>"Arrêter et enregistrer"</button>
                    </div>
                }
            })}

            <Show when=move || creating.get()>
                <form class="inline-create-card" on:submit=move |event| {
                    event.prevent_default();
                    match data.try_update(|state| state.create_project(
                        client_id.get(),
                        &name.get(),
                        &code.get(),
                        cents(&budget.get()),
                        &notes.get(),
                    )) {
                        Some(Ok(_)) => {
                            name.set(String::new());
                            code.set(String::new());
                            budget.set(String::new());
                            notes.set(String::new());
                            creating.set(false);
                            notice.set(Some("Projet créé.".into()));
                        }
                        Some(Err(error)) => notice.set(Some(error)),
                        None => notice.set(Some("Création impossible.".into())),
                    }
                }>
                    <div class="section-heading"><div><h2>"Nouveau projet"</h2><p>"Le budget sert de repère, il ne bloque jamais la saisie."</p></div></div>
                    <div class="form-row">
                        <label>"Client"<select on:change=move |event| client_id.set(Uuid::parse_str(&select(event)).unwrap_or(Uuid::nil()))>{move || data.get().clients.into_iter().filter(|client| !client.archived).map(|client| view! { <option value=client.id.to_string()>{client.company_name}</option> }).collect_view()}</select></label>
                        <label>"Nom"<input required prop:value=move || name.get() on:input=move |event| name.set(input(event))/></label>
                    </div>
                    <div class="form-row">
                        <label>"Code"<input placeholder="SITE-2026" prop:value=move || code.get() on:input=move |event| code.set(input(event))/></label>
                        <label>"Budget HT"<input inputmode="decimal" placeholder="5000.00" prop:value=move || budget.get() on:input=move |event| budget.set(input(event))/></label>
                    </div>
                    <label>"Notes"<textarea rows="2" prop:value=move || notes.get() on:input=move |event| notes.set(textarea(event))></textarea></label>
                    <div class="form-actions"><button class="secondary-button" type="button" on:click=move |_| creating.set(false)>"Annuler"</button><button class="primary-button" type="submit">"Créer le projet"</button></div>
                </form>
            </Show>

            <div class="project-grid">
                {move || {
                    let snapshot = data.get();
                    snapshot.projects.clone().into_iter().map(|project| {
                        let client_name = snapshot.client(project.client_id).map(|client| client.company_name.clone()).unwrap_or_else(|| "Client inconnu".into());
                        let spent = snapshot.project_activity_total_cents(project.id);
                        let progress = if project.budget_cents > 0 { ((spent as f64 / project.budget_cents as f64) * 100.0).clamp(0.0, 100.0) } else { 0.0 };
                        let project_id = project.id;
                        let active = project.status == ProjectStatus::Active;
                        let timer_running = snapshot.running_timer.is_some();
                        view! {
                            <article class="project-card">
                                <div class="project-card-head"><div><small>{if project.code.is_empty() { "Projet".into() } else { project.code.clone() }}</small><h2>{project.name}</h2><p>{client_name}</p></div><span class="status status-issued">{project.status.label()}</span></div>
                                <div class="project-budget"><div><span>"Activité valorisée"</span><strong>{format_money(spent, &project.currency)}</strong></div><div><span>"Budget"</span><strong>{if project.budget_cents > 0 { format_money(project.budget_cents, &project.currency) } else { "Non défini".into() }}</strong></div></div>
                                <div class="progress-track"><i style=format!("width:{progress:.1}%")></i></div>
                                <p class="project-notes">{project.notes}</p>
                                <div class="project-actions">
                                    <button class="primary-button" disabled=move || !active || timer_running on:click=move |_| {
                                        let note = ask_note("Que fais-tu sur ce projet ?", "Travail projet").unwrap_or_default();
                                        match data.try_update(|state| state.start_timer(project_id, &note, Utc::now())) {
                                            Some(Ok(())) => notice.set(Some("Minuteur démarré.".into())),
                                            Some(Err(error)) => notice.set(Some(error)),
                                            None => notice.set(Some("Démarrage impossible.".into())),
                                        }
                                    }>"▶ Démarrer"</button>
                                    <button class="secondary-button" on:click=move |_| {
                                        data.update(|state| {
                                            let mut changed = None;
                                            if let Some(project) = state.projects.iter_mut().find(|project| project.id == project_id) {
                                                project.status = if project.status == ProjectStatus::Active { ProjectStatus::Paused } else { ProjectStatus::Active };
                                                changed = Some(project.status);
                                            }
                                            if let Some(status) = changed { state.record_audit("project", project_id, "project_status_changed", status.label()); }
                                        });
                                    }>{if active { "Mettre en pause" } else { "Réactiver" }}</button>
                                </div>
                            </article>
                        }
                    }).collect_view()
                }}
            </div>
            <Show when=move || data.get().projects.is_empty()>
                <div class="empty-state"><strong>"Aucun projet"</strong><span>"Crée ton premier projet pour suivre le temps et le budget au même endroit."</span></div>
            </Show>
        </section>
    }
}

#[component]
pub fn QuotesPage(data: RwSignal<AppData>, notice: RwSignal<Option<String>>) -> impl IntoView {
    let creating = RwSignal::new(false);
    let first_client = data
        .get_untracked()
        .clients
        .iter()
        .find(|client| !client.archived)
        .map(|client| client.id)
        .unwrap_or(Uuid::nil());
    let client_id = RwSignal::new(first_client);
    let description = RwSignal::new(String::new());
    let quantity = RwSignal::new(1.0_f64);
    let unit = RwSignal::new(InvoiceUnit::Item);
    let price = RwSignal::new(String::new());
    let validity = RwSignal::new(30_i64);
    let note = RwSignal::new(String::new());

    view! {
        <section class="page productivity-page">
            <div class="page-heading">
                <div><h1>"Devis"</h1><p>"Prépare, fais accepter puis convertis sans ressaisie en facture brouillon."</p></div>
                <button class="primary-button" on:click=move |_| creating.update(|value| *value = !*value)>"+ Nouveau devis"</button>
            </div>
            <Show when=move || creating.get()>
                <form class="inline-create-card" on:submit=move |event| {
                    event.prevent_default();
                    match data.try_update(|state| state.create_quote(
                        client_id.get(),
                        &description.get(),
                        quantity.get(),
                        unit.get(),
                        cents(&price.get()),
                        &note.get(),
                        Local::now().date_naive(),
                        validity.get(),
                    )) {
                        Some(Ok(_)) => {
                            description.set(String::new());
                            price.set(String::new());
                            note.set(String::new());
                            creating.set(false);
                            notice.set(Some("Devis brouillon créé.".into()));
                        }
                        Some(Err(error)) => notice.set(Some(error)),
                        None => notice.set(Some("Création impossible.".into())),
                    }
                }>
                    <div class="section-heading"><div><h2>"Nouveau devis"</h2><p>"Une ligne claire suffit pour démarrer; la conversion créera une facture modifiable."</p></div></div>
                    <div class="form-row"><label>"Client"<select on:change=move |event| client_id.set(Uuid::parse_str(&select(event)).unwrap_or(Uuid::nil()))>{move || data.get().clients.into_iter().filter(|client| !client.archived).map(|client| view! { <option value=client.id.to_string()>{client.company_name}</option> }).collect_view()}</select></label><label>"Validité (jours)"<input type="number" min="1" prop:value=move || validity.get() on:input=move |event| validity.set(input(event).parse().unwrap_or(30))/></label></div>
                    <label>"Prestation"<input required prop:value=move || description.get() on:input=move |event| description.set(input(event))/></label>
                    <div class="form-row quote-line-form"><label>"Quantité"<input type="number" min="0.01" step="0.01" prop:value=move || quantity.get() on:input=move |event| quantity.set(input(event).parse().unwrap_or(1.0))/></label><label>"Unité"<select on:change=move |event| unit.set(match select(event).as_str() { "day" => InvoiceUnit::Day, "hour" => InvoiceUnit::Hour, _ => InvoiceUnit::Item })><option value="item">"Forfait"</option><option value="day">"Jour"</option><option value="hour">"Heure"</option></select></label><label>"Prix unitaire HT"<input inputmode="decimal" required prop:value=move || price.get() on:input=move |event| price.set(input(event))/></label></div>
                    <label>"Note"<textarea rows="2" prop:value=move || note.get() on:input=move |event| note.set(textarea(event))></textarea></label>
                    <div class="form-actions"><button class="secondary-button" type="button" on:click=move |_| creating.set(false)>"Annuler"</button><button class="primary-button" type="submit">"Créer le devis"</button></div>
                </form>
            </Show>

            <div class="quote-list">
                {move || {
                    let snapshot = data.get();
                    snapshot.quotes.clone().into_iter().map(|quote| {
                        let quote_id = quote.id;
                        let client = snapshot.client(quote.client_id).map(|client| client.company_name.clone()).unwrap_or_else(|| "Client inconnu".into());
                        let status = quote.status;
                        view! {
                            <article class="quote-card">
                                <div><small>{quote.number.clone()}</small><h2>{client}</h2><p>{quote.items.first().map(|item| item.description.clone()).unwrap_or_default()}</p></div>
                                <div class="quote-meta"><span>{format!("Valide jusqu’au {}", quote.valid_until.format("%d/%m/%Y"))}</span><strong>{format_money(quote.total_cents(), &quote.currency)}</strong><span class="status status-issued">{status.label()}</span></div>
                                <div class="quote-actions">
                                    <Show when=move || status == QuoteStatus::Draft><button class="secondary-button compact" on:click=move |_| {
                                        match data.try_update(|state| state.update_quote_status(quote_id, QuoteStatus::Sent)) { Some(Ok(())) => notice.set(Some("Devis marqué comme envoyé.".into())), Some(Err(error)) => notice.set(Some(error)), None => {} }
                                    }>"Marquer envoyé"</button></Show>
                                    <Show when=move || status == QuoteStatus::Sent><button class="secondary-button compact" on:click=move |_| {
                                        match data.try_update(|state| state.update_quote_status(quote_id, QuoteStatus::Accepted)) { Some(Ok(())) => notice.set(Some("Devis accepté.".into())), Some(Err(error)) => notice.set(Some(error)), None => {} }
                                    }>"Marquer accepté"</button></Show>
                                    <Show when=move || status == QuoteStatus::Accepted><button class="primary-button compact" on:click=move |_| {
                                        match data.try_update(|state| state.convert_quote_to_invoice(quote_id, Local::now().date_naive())) { Some(Ok(_)) => notice.set(Some("Facture brouillon créée depuis le devis. Ouvre Factures pour la vérifier.".into())), Some(Err(error)) => notice.set(Some(error)), None => {} }
                                    }>"Convertir en facture"</button></Show>
                                </div>
                            </article>
                        }
                    }).collect_view()
                }}
            </div>
            <Show when=move || data.get().quotes.is_empty()><div class="empty-state"><strong>"Aucun devis"</strong><span>"Crée un devis, fais-le accepter puis transforme-le en facture sans double saisie."</span></div></Show>
        </section>
    }
}
