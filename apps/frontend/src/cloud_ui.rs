use leptos::{ev, prelude::*};
use simple_free_domain::AppData;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use crate::cloud::{self, AuthSession, CloudConfig, CloudSnapshot, SignupOutcome, SyncOutcome};

fn input(event: ev::Event) -> String {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|input| input.value())
        .unwrap_or_default()
}

async fn keep_session(
    session_signal: RwSignal<Option<AuthSession>>,
    session: AuthSession,
) -> Result<(), String> {
    cloud::save_refresh_token(&session.refresh_token).await?;
    session_signal.set(Some(session));
    Ok(())
}

#[component]
pub fn CloudAccount(data: RwSignal<AppData>, notice: RwSignal<Option<String>>) -> impl IntoView {
    let initial_config = cloud::load_config();
    let api_url = RwSignal::new(initial_config.api_url.clone());
    let config = RwSignal::new(initial_config);
    let email = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let session = RwSignal::new(None::<AuthSession>);
    let factors = RwSignal::new(Vec::<cloud::MfaFactor>::new());
    let enrollment = RwSignal::new(None::<cloud::TotpEnrollment>);
    let challenge = RwSignal::new(None::<(String, String)>);
    let mfa_code = RwSignal::new(String::new());
    let conflict = RwSignal::new(None::<CloudSnapshot>);

    if config.get_untracked().normalized().is_ok() {
        spawn_local(async move {
            let Some(refresh_token) = cloud::load_refresh_token().await.ok().flatten() else {
                return;
            };
            match cloud::refresh_session(&config.get_untracked(), &refresh_token).await {
                Ok(restored) => {
                    if let Err(error) = keep_session(session, restored).await {
                        notice.set(Some(error));
                    }
                }
                Err(_) => {
                    let _ = cloud::clear_refresh_token().await;
                }
            }
        });
    }

    let refresh_factors = move || {
        let Some(current) = session.get_untracked() else {
            return;
        };
        busy.set(true);
        spawn_local(async move {
            match cloud::list_factors(&config.get_untracked(), &current.access_token).await {
                Ok(items) => factors.set(items),
                Err(error) => notice.set(Some(error)),
            }
            busy.set(false);
        });
    };

    view! {
        <section class="page cloud-account-page">
            <div class="page-heading">
                <div>
                    <h1>"Compte & cloud privé"</h1>
                    <p>"Optionnel : le mode local reste pleinement utilisable sans compte."</p>
                </div>
                <span class=move || if session.get().is_some() { "status-pill ready-pill" } else { "status-pill disabled-pill" }>
                    {move || if session.get().is_some() { "Connecté" } else { "Local uniquement" }}
                </span>
            </div>

            <article class="settings-card cloud-config-card">
                <span class="settings-card-icon">"API"</span>
                <div class="cloud-card-body">
                    <h2>"Serveur Simple Free"</h2>
                    <p>"Indique uniquement l’adresse de ton API. L’URL et les clés Supabase restent sur le serveur et ne sont jamais intégrées à l’application."</p>
                    <label>"URL de l’API"
                        <input
                            type="url"
                            placeholder="https://api.ton-domaine.example"
                            prop:value=move || api_url.get()
                            on:input=move |event| api_url.set(input(event))
                        />
                    </label>
                    <button class="secondary-button" type="button" on:click=move |_| {
                        let candidate = CloudConfig { api_url: api_url.get_untracked() };
                        match cloud::save_config(&candidate) {
                            Ok(saved) => {
                                config.set(saved);
                                notice.set(Some("Configuration cloud enregistrée localement.".into()));
                            }
                            Err(error) => notice.set(Some(error)),
                        }
                    }>"Enregistrer l’adresse"</button>
                </div>
            </article>

            <Show
                when=move || session.get().is_none()
                fallback=move || {
                    let current = session.get().expect("session checked");
                    let current_email = current.user.email.clone().unwrap_or_else(|| "Compte Supabase".into());
                    view! {
                        <div class="cloud-authenticated-grid">
                            <article class="settings-card cloud-session-card">
                                <span class="settings-card-icon">"✓"</span>
                                <div class="cloud-card-body">
                                    <h2>"Session sécurisée"</h2>
                                    <p>{current_email}</p>
                                    <small>"Le jeton de renouvellement est conservé dans le trousseau du système sur desktop. Le jeton d’accès reste en mémoire."</small>
                                    <button class="secondary-button" disabled=move || busy.get() on:click=move |_| {
                                        let Some(current) = session.get_untracked() else { return; };
                                        busy.set(true);
                                        spawn_local(async move {
                                            match cloud::sign_out(&config.get_untracked(), &current.access_token).await {
                                                Ok(()) => {
                                                    session.set(None);
                                                    factors.set(vec![]);
                                                    notice.set(Some("Toutes les sessions ont été révoquées.".into()));
                                                }
                                                Err(error) => notice.set(Some(error)),
                                            }
                                            busy.set(false);
                                        });
                                    }>"Se déconnecter partout"</button>
                                </div>
                            </article>

                            <article class="settings-card cloud-sync-card">
                                <span class="settings-card-icon">"↻"</span>
                                <div class="cloud-card-body">
                                    <h2>"Synchronisation chiffrée en transit"</h2>
                                    <p>"Compare l’état local, l’état cloud et la dernière version confirmée. Aucun conflit n’est écrasé automatiquement."</p>
                                    <button class="primary-button" disabled=move || busy.get() on:click=move |_| {
                                        let Some(current) = session.get_untracked() else { return; };
                                        let local = data.get_untracked();
                                        busy.set(true);
                                        spawn_local(async move {
                                            match cloud::synchronize(&config.get_untracked(), &current, &local).await {
                                                Ok(SyncOutcome::NoChange) => notice.set(Some("Local et cloud sont déjà identiques.".into())),
                                                Ok(SyncOutcome::Uploaded) => notice.set(Some("État local envoyé vers ton cloud privé.".into())),
                                                Ok(SyncOutcome::Downloaded(remote)) => {
                                                    data.set(remote);
                                                    notice.set(Some("Version cloud restaurée localement.".into()));
                                                }
                                                Ok(SyncOutcome::Conflict(remote)) => {
                                                    conflict.set(Some(remote));
                                                    notice.set(Some("Conflit détecté : choisis explicitement la version à conserver.".into()));
                                                }
                                                Err(error) => notice.set(Some(error)),
                                            }
                                            busy.set(false);
                                        });
                                    }>"Synchroniser maintenant"</button>
                                    <Show when=move || conflict.get().is_some()>
                                        <div class="sync-conflict-actions">
                                            <strong>"Conflit non destructif"</strong>
                                            <button class="secondary-button" disabled=move || busy.get() on:click=move |_| {
                                                let (Some(current), Some(remote)) = (session.get_untracked(), conflict.get_untracked()) else { return; };
                                                match cloud::accept_remote(&remote) {
                                                    Ok(restored) => {
                                                        data.set(restored);
                                                        conflict.set(None);
                                                        notice.set(Some("Version cloud choisie.".into()));
                                                    }
                                                    Err(error) => notice.set(Some(error)),
                                                }
                                                let _ = current;
                                            }>"Utiliser la version cloud"</button>
                                            <button class="secondary-button" disabled=move || busy.get() on:click=move |_| {
                                                let Some(current) = session.get_untracked() else { return; };
                                                let local = data.get_untracked();
                                                busy.set(true);
                                                spawn_local(async move {
                                                    match cloud::force_upload(&config.get_untracked(), &current, &local).await {
                                                        Ok(()) => {
                                                            conflict.set(None);
                                                            notice.set(Some("Version locale conservée et envoyée au cloud.".into()));
                                                        }
                                                        Err(error) => notice.set(Some(error)),
                                                    }
                                                    busy.set(false);
                                                });
                                            }>"Conserver la version locale"</button>
                                        </div>
                                    </Show>
                                </div>
                            </article>
                        </div>

                        <article class="settings-card cloud-mfa-card">
                            <span class="settings-card-icon">"2FA"</span>
                            <div class="cloud-card-body">
                                <h2>"Double authentification TOTP"</h2>
                                <p>"Associe une application comme Aegis, 2FAS, Ente Auth ou Bitwarden."</p>
                                <div class="inline-actions">
                                    <button class="secondary-button" disabled=move || busy.get() on:click=move |_| refresh_factors()>"Afficher mes facteurs"</button>
                                    <button class="primary-button" disabled=move || busy.get() on:click=move |_| {
                                        let Some(current) = session.get_untracked() else { return; };
                                        busy.set(true);
                                        spawn_local(async move {
                                            match cloud::enroll_totp(&config.get_untracked(), &current.access_token).await {
                                                Ok(item) => {
                                                    let factor_id = item.id.clone();
                                                    enrollment.set(Some(item));
                                                    match cloud::challenge_factor(&config.get_untracked(), &current.access_token, &factor_id).await {
                                                        Ok(item) => challenge.set(Some((factor_id, item.id))),
                                                        Err(error) => notice.set(Some(error)),
                                                    }
                                                }
                                                Err(error) => notice.set(Some(error)),
                                            }
                                            busy.set(false);
                                        });
                                    }>"Ajouter un authentificateur"</button>
                                </div>
                                <Show when=move || enrollment.get().is_some()>
                                    {move || enrollment.get().map(|item| {
                                        let qr = item.totp.qr_code.clone();
                                        let safe_qr = qr.starts_with("data:image/").then_some(qr);
                                        view! {
                                            <div class="mfa-enrollment">
                                                {safe_qr.map(|src| view! { <img src=src alt="QR code TOTP"/> })}
                                                <label>"Clé manuelle"<input readonly value=item.totp.secret/></label>
                                                <small>"Scanne le QR code ou saisis la clé, puis confirme avec le code à 6 chiffres."</small>
                                            </div>
                                        }
                                    })}
                                </Show>
                                <For
                                    each=move || factors.get()
                                    key=|factor| factor.id.clone()
                                    children=move |factor| {
                                        let factor_id_for_challenge = factor.id.clone();
                                        let factor_id_for_delete = factor.id.clone();
                                        view! {
                                            <div class="mfa-factor-row">
                                                <span><strong>{factor.friendly_name.unwrap_or_else(|| "Authentificateur".into())}</strong><small>{factor.status}</small></span>
                                                <button class="secondary-button compact" disabled=move || busy.get() on:click=move |_| {
                                                    let Some(current) = session.get_untracked() else { return; };
                                                    let factor_id = factor_id_for_challenge.clone();
                                                    busy.set(true);
                                                    spawn_local(async move {
                                                        match cloud::challenge_factor(&config.get_untracked(), &current.access_token, &factor_id).await {
                                                            Ok(item) => {
                                                                challenge.set(Some((factor_id, item.id)));
                                                                notice.set(Some("Saisis maintenant le code à 6 chiffres.".into()));
                                                            }
                                                            Err(error) => notice.set(Some(error)),
                                                        }
                                                        busy.set(false);
                                                    });
                                                }>"Vérifier"</button>
                                                <button class="danger-button compact" disabled=move || busy.get() on:click=move |_| {
                                                    let Some(current) = session.get_untracked() else { return; };
                                                    let factor_id = factor_id_for_delete.clone();
                                                    busy.set(true);
                                                    spawn_local(async move {
                                                        match cloud::unenroll_factor(&config.get_untracked(), &current.access_token, &factor_id).await {
                                                            Ok(()) => {
                                                                factors.update(|items| items.retain(|item| item.id != factor_id));
                                                                notice.set(Some("Authentificateur retiré.".into()));
                                                            }
                                                            Err(error) => notice.set(Some(error)),
                                                        }
                                                        busy.set(false);
                                                    });
                                                }>"Retirer"</button>
                                            </div>
                                        }
                                    }
                                />
                                <Show when=move || challenge.get().is_some()>
                                    <div class="mfa-verify-row">
                                        <input
                                            inputmode="numeric"
                                            maxlength="6"
                                            placeholder="123456"
                                            prop:value=move || mfa_code.get()
                                            on:input=move |event| mfa_code.set(input(event))
                                        />
                                        <button class="primary-button" disabled=move || busy.get() on:click=move |_| {
                                            let (Some(current), Some((factor_id, challenge_id))) = (session.get_untracked(), challenge.get_untracked()) else { return; };
                                            let code = mfa_code.get_untracked();
                                            busy.set(true);
                                            spawn_local(async move {
                                                match cloud::verify_factor(&config.get_untracked(), &current.access_token, &factor_id, &challenge_id, &code).await {
                                                    Ok(upgraded) => match keep_session(session, upgraded).await {
                                                        Ok(()) => {
                                                            challenge.set(None);
                                                            mfa_code.set(String::new());
                                                            refresh_factors();
                                                            notice.set(Some("Double authentification vérifiée. Session AAL2 active.".into()));
                                                        }
                                                        Err(error) => notice.set(Some(error)),
                                                    },
                                                    Err(error) => notice.set(Some(error)),
                                                }
                                                busy.set(false);
                                            });
                                        }>"Confirmer le code"</button>
                                    </div>
                                </Show>
                            </div>
                        </article>

                        <div class="danger-zone">
                            <div><h2>"Supprimer le compte cloud"</h2><p>"Supprime le compte et toutes ses données distantes. Les données SQLite locales restent sur cet appareil."</p></div>
                            <button class="danger-button" disabled=move || busy.get() on:click=move |_| {
                                let confirmed = web_sys::window()
                                    .and_then(|window| window.confirm_with_message("Supprimer définitivement le compte cloud et ses données distantes ?").ok())
                                    .unwrap_or(false);
                                if !confirmed { return; }
                                let Some(current) = session.get_untracked() else { return; };
                                busy.set(true);
                                spawn_local(async move {
                                    match cloud::delete_account(&config.get_untracked(), &current.access_token).await {
                                        Ok(()) => {
                                            session.set(None);
                                            factors.set(vec![]);
                                            conflict.set(None);
                                            notice.set(Some("Compte cloud et données distantes supprimés. Les données locales sont conservées.".into()));
                                        }
                                        Err(error) => notice.set(Some(error)),
                                    }
                                    busy.set(false);
                                });
                            }>"Supprimer définitivement"</button>
                        </div>
                    }
                }
            >
                <article class="settings-card cloud-login-card">
                    <span class="settings-card-icon">"@"</span>
                    <form class="cloud-card-body" on:submit=move |event| event.prevent_default()>
                        <h2>"Connexion privée"</h2>
                        <p>"Ton mot de passe n’est jamais enregistré par Simple Free."</p>
                        <label>"Email"
                            <input type="email" autocomplete="email" prop:value=move || email.get() on:input=move |event| email.set(input(event))/>
                        </label>
                        <label>"Mot de passe"
                            <input type="password" minlength="12" autocomplete="current-password" prop:value=move || password.get() on:input=move |event| password.set(input(event))/>
                        </label>
                        <div class="inline-actions">
                            <button class="primary-button" type="button" disabled=move || busy.get() on:click=move |_| {
                                let email_value = email.get_untracked();
                                let password_value = password.get_untracked();
                                busy.set(true);
                                spawn_local(async move {
                                    match cloud::sign_in(&config.get_untracked(), &email_value, &password_value).await {
                                        Ok(current) => match keep_session(session, current).await {
                                            Ok(()) => {
                                                password.set(String::new());
                                                notice.set(Some("Connexion sécurisée établie.".into()));
                                            }
                                            Err(error) => notice.set(Some(error)),
                                        },
                                        Err(error) => notice.set(Some(error)),
                                    }
                                    busy.set(false);
                                });
                            }>"Se connecter"</button>
                            <button class="secondary-button" type="button" disabled=move || busy.get() on:click=move |_| {
                                let email_value = email.get_untracked();
                                let password_value = password.get_untracked();
                                busy.set(true);
                                spawn_local(async move {
                                    match cloud::sign_up(&config.get_untracked(), &email_value, &password_value).await {
                                        Ok(SignupOutcome::SignedIn(current)) => match keep_session(session, current).await {
                                            Ok(()) => {
                                                password.set(String::new());
                                                notice.set(Some("Compte créé et connecté.".into()));
                                            }
                                            Err(error) => notice.set(Some(error)),
                                        },
                                        Ok(SignupOutcome::ConfirmationRequired) => {
                                            password.set(String::new());
                                            notice.set(Some("Compte créé. Confirme l’adresse avec l’email reçu avant de te connecter.".into()));
                                        }
                                        Err(error) => notice.set(Some(error)),
                                    }
                                    busy.set(false);
                                });
                            }>"Créer mon compte"</button>
                            <button class="text-button" type="button" disabled=move || busy.get() on:click=move |_| {
                                let email_value = email.get_untracked();
                                busy.set(true);
                                spawn_local(async move {
                                    match cloud::recover_password(&config.get_untracked(), &email_value).await {
                                        Ok(()) => notice.set(Some("Si ce compte existe, un email de récupération vient d’être envoyé.".into())),
                                        Err(error) => notice.set(Some(error)),
                                    }
                                    busy.set(false);
                                });
                            }>"Mot de passe oublié"</button>
                        </div>
                        <small>"Minimum 12 caractères. Active aussi la protection contre les mots de passe compromis et le CAPTCHA dans ton projet Supabase."</small>
                    </form>
                </article>
            </Show>
        </section>
    }
}
