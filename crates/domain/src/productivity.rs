use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    ActivityEntry, AppData, BillingUnit, Invoice, InvoiceItem, InvoiceKind, InvoiceStatus,
    InvoiceUnit, TaxMode,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    #[default]
    Active,
    Paused,
    Completed,
}

impl ProjectStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Actif",
            Self::Paused => "En pause",
            Self::Completed => "Terminé",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: Uuid,
    pub client_id: Uuid,
    pub name: String,
    pub code: String,
    pub status: ProjectStatus,
    pub budget_cents: i64,
    pub currency: String,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QuoteStatus {
    #[default]
    Draft,
    Sent,
    Accepted,
    Rejected,
    Expired,
    Converted,
}

impl QuoteStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Brouillon",
            Self::Sent => "Envoyé",
            Self::Accepted => "Accepté",
            Self::Rejected => "Refusé",
            Self::Expired => "Expiré",
            Self::Converted => "Converti",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub id: Uuid,
    pub number: String,
    pub client_id: Uuid,
    pub issue_date: NaiveDate,
    pub valid_until: NaiveDate,
    pub currency: String,
    pub status: QuoteStatus,
    pub items: Vec<InvoiceItem>,
    pub note: String,
    pub converted_invoice_id: Option<Uuid>,
    pub updated_at: String,
}

impl Quote {
    pub fn subtotal_cents(&self) -> i64 {
        self.items.iter().map(InvoiceItem::subtotal_cents).sum()
    }

    pub fn tax_cents(&self) -> i64 {
        self.items.iter().map(InvoiceItem::tax_cents).sum()
    }

    pub fn total_cents(&self) -> i64 {
        self.items.iter().map(InvoiceItem::total_cents).sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payment {
    pub id: Uuid,
    pub invoice_id: Uuid,
    pub paid_on: NaiveDate,
    pub amount_cents: i64,
    pub method: String,
    pub reference: String,
    pub recorded_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionReminder {
    pub id: Uuid,
    pub invoice_id: Uuid,
    pub sent_on: NaiveDate,
    pub channel: String,
    pub note: String,
    pub recorded_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningTimer {
    pub id: Uuid,
    pub project_id: Uuid,
    pub client_id: Uuid,
    pub note: String,
    pub started_at: DateTime<Utc>,
}

impl AppData {
    pub fn create_project(
        &mut self,
        client_id: Uuid,
        name: &str,
        code: &str,
        budget_cents: i64,
        notes: &str,
    ) -> Result<Uuid, String> {
        let client = self
            .client(client_id)
            .ok_or_else(|| "Client introuvable.".to_string())?;
        if name.trim().is_empty() {
            return Err("Le nom du projet est obligatoire.".into());
        }
        if budget_cents < 0 {
            return Err("Le budget ne peut pas être négatif.".into());
        }
        let id = Uuid::new_v4();
        self.projects.insert(
            0,
            Project {
                id,
                client_id,
                name: name.trim().into(),
                code: code.trim().into(),
                status: ProjectStatus::Active,
                budget_cents,
                currency: client.currency.clone(),
                notes: notes.trim().into(),
                created_at: Utc::now().to_rfc3339(),
            },
        );
        self.record_audit("project", id, "project_created", name.trim());
        Ok(id)
    }

    pub fn project_activity_total_cents(&self, project_id: Uuid) -> i64 {
        self.activities
            .iter()
            .filter(|entry| entry.project_id == Some(project_id))
            .map(ActivityEntry::amount_cents)
            .sum()
    }

    pub fn start_timer(
        &mut self,
        project_id: Uuid,
        note: &str,
        started_at: DateTime<Utc>,
    ) -> Result<(), String> {
        if self.running_timer.is_some() {
            return Err("Un minuteur est déjà en cours.".into());
        }
        let project = self
            .projects
            .iter()
            .find(|project| project.id == project_id)
            .ok_or_else(|| "Projet introuvable.".to_string())?;
        if project.status != ProjectStatus::Active {
            return Err("Le minuteur ne peut démarrer que sur un projet actif.".into());
        }
        let timer = RunningTimer {
            id: Uuid::new_v4(),
            project_id,
            client_id: project.client_id,
            note: note.trim().into(),
            started_at,
        };
        self.running_timer = Some(timer);
        self.record_audit("project", project_id, "timer_started", note.trim());
        Ok(())
    }

    pub fn stop_timer(&mut self, stopped_at: DateTime<Utc>) -> Result<Uuid, String> {
        let timer = self
            .running_timer
            .clone()
            .ok_or_else(|| "Aucun minuteur en cours.".to_string())?;
        let elapsed = stopped_at - timer.started_at;
        if elapsed.num_seconds() <= 0 {
            return Err("La durée du minuteur est invalide.".into());
        }
        let half_hours = (elapsed.num_seconds() as f64 / 1_800.0).ceil().max(1.0);
        let quantity = half_hours * 0.5;
        let rate_cents = self
            .client(timer.client_id)
            .and_then(|client| {
                client
                    .rates
                    .iter()
                    .find(|rate| rate.unit == BillingUnit::Hour && rate.is_default)
                    .or_else(|| {
                        client
                            .rates
                            .iter()
                            .find(|rate| rate.unit == BillingUnit::Hour)
                    })
            })
            .map(|rate| rate.amount_cents)
            .ok_or_else(|| {
                "Ajoute un tarif horaire au client avant d’arrêter le minuteur.".to_string()
            })?;
        let currency = self
            .client(timer.client_id)
            .map(|client| client.currency.clone())
            .unwrap_or_else(|| self.profile.currency.clone());
        let id = Uuid::new_v4();
        self.activities.insert(
            0,
            ActivityEntry {
                id,
                date: stopped_at.date_naive(),
                client_id: timer.client_id,
                project_id: Some(timer.project_id),
                quantity,
                unit: BillingUnit::Hour,
                rate_cents,
                currency,
                note: if timer.note.is_empty() {
                    "Temps projet".into()
                } else {
                    timer.note
                },
                invoice_id: None,
            },
        );
        self.running_timer = None;
        self.record_audit(
            "project",
            timer.project_id,
            "timer_stopped",
            format!("{quantity:.1} h ajoutée à l’activité"),
        );
        Ok(id)
    }

    pub fn next_quote_number(&self, date: NaiveDate) -> String {
        let prefix = format!("D{}-", date.year());
        let next = self
            .quotes
            .iter()
            .filter_map(|quote| quote.number.strip_prefix(&prefix))
            .filter_map(|suffix| suffix.parse::<u32>().ok())
            .max()
            .unwrap_or_default()
            + 1;
        format!("{prefix}{next:03}")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_quote(
        &mut self,
        client_id: Uuid,
        description: &str,
        quantity: f64,
        unit: InvoiceUnit,
        unit_price_cents: i64,
        note: &str,
        issue_date: NaiveDate,
        validity_days: i64,
    ) -> Result<Uuid, String> {
        let client = self
            .client(client_id)
            .ok_or_else(|| "Client introuvable.".to_string())?;
        if description.trim().is_empty() || !quantity.is_finite() || quantity <= 0.0 {
            return Err("La prestation et une quantité positive sont obligatoires.".into());
        }
        if unit_price_cents <= 0 {
            return Err("Le prix du devis doit être positif.".into());
        }
        let id = Uuid::new_v4();
        let quote = Quote {
            id,
            number: self.next_quote_number(issue_date),
            client_id,
            issue_date,
            valid_until: issue_date + Duration::days(validity_days.max(1)),
            currency: client.currency.clone(),
            status: QuoteStatus::Draft,
            items: vec![InvoiceItem {
                id: Uuid::new_v4(),
                description: description.trim().into(),
                quantity,
                unit,
                unit_price_cents,
                tax_rate_basis_points: if self.profile.tax_mode == TaxMode::Exempt {
                    0
                } else {
                    self.profile.default_tax_rate_basis_points
                },
                tax_exemption: self.profile.vat_exemption_text.clone(),
                source_activity_ids: vec![],
            }],
            note: note.trim().into(),
            converted_invoice_id: None,
            updated_at: Utc::now().to_rfc3339(),
        };
        self.quotes.insert(0, quote);
        self.record_audit("quote", id, "quote_created", "Devis brouillon créé");
        Ok(id)
    }

    pub fn update_quote_status(
        &mut self,
        quote_id: Uuid,
        status: QuoteStatus,
    ) -> Result<(), String> {
        let quote = self
            .quotes
            .iter_mut()
            .find(|quote| quote.id == quote_id)
            .ok_or_else(|| "Devis introuvable.".to_string())?;
        if quote.status == QuoteStatus::Converted {
            return Err("Un devis converti ne peut plus changer de statut.".into());
        }
        quote.status = status;
        quote.updated_at = Utc::now().to_rfc3339();
        self.record_audit("quote", quote_id, "quote_status_changed", status.label());
        Ok(())
    }

    pub fn convert_quote_to_invoice(
        &mut self,
        quote_id: Uuid,
        date: NaiveDate,
    ) -> Result<Uuid, String> {
        let quote = self
            .quotes
            .iter()
            .find(|quote| quote.id == quote_id)
            .cloned()
            .ok_or_else(|| "Devis introuvable.".to_string())?;
        if quote.status != QuoteStatus::Accepted {
            return Err("Le devis doit être accepté avant sa conversion.".into());
        }
        let client = self
            .client(quote.client_id)
            .cloned()
            .ok_or_else(|| "Client introuvable.".to_string())?;
        let id = Uuid::new_v4();
        let mut items = quote.items;
        for item in &mut items {
            item.id = Uuid::new_v4();
        }
        self.invoices.insert(
            0,
            Invoice {
                id,
                number: self.next_invoice_number(date),
                client_id: client.id,
                issuer: self.profile.party_snapshot(),
                customer: client.party_snapshot(),
                delivery_address: client.delivery_address.clone(),
                issue_date: date,
                due_date: date + Duration::days(client.payment_terms_days as i64),
                service_date: date,
                period_start: date,
                period_end: date,
                currency: quote.currency,
                status: InvoiceStatus::Draft,
                kind: InvoiceKind::Invoice,
                source_invoice_id: None,
                correction_reason: format!("Créée depuis le devis {}", quote.number),
                paid_at: None,
                template: self.profile.default_invoice_template,
                items,
                purchase_order: format!("Devis {}", quote.number),
                operation_category: "Prestation de services".into(),
                vat_on_debits: self.profile.vat_on_debits,
                note: quote.note,
                custom_fields: vec![],
                terms: self.profile.legal_terms_snapshot(),
                locked_at: None,
                updated_at: Utc::now().to_rfc3339(),
                revision_count: 0,
            },
        );
        if let Some(stored) = self.quotes.iter_mut().find(|quote| quote.id == quote_id) {
            stored.status = QuoteStatus::Converted;
            stored.converted_invoice_id = Some(id);
            stored.updated_at = Utc::now().to_rfc3339();
        }
        self.record_audit(
            "quote",
            quote_id,
            "quote_converted",
            format!("Facture brouillon créée : {id}"),
        );
        Ok(id)
    }

    pub fn invoice_paid_cents(&self, invoice_id: Uuid) -> i64 {
        self.payments
            .iter()
            .filter(|payment| payment.invoice_id == invoice_id)
            .map(|payment| payment.amount_cents)
            .sum()
    }

    pub fn record_payment(
        &mut self,
        invoice_id: Uuid,
        amount_cents: i64,
        paid_on: NaiveDate,
        method: &str,
        reference: &str,
    ) -> Result<Uuid, String> {
        let invoice = self
            .invoice(invoice_id)
            .cloned()
            .ok_or_else(|| "Facture introuvable.".to_string())?;
        if !invoice.is_locked() || invoice.kind == InvoiceKind::CreditNote {
            return Err("Un paiement ne peut être enregistré que sur une facture émise.".into());
        }
        if amount_cents <= 0 {
            return Err("Le montant du paiement doit être positif.".into());
        }
        let paid_before = self.invoice_paid_cents(invoice_id);
        if paid_before + amount_cents > invoice.total_cents() {
            return Err("Le paiement dépasse le solde restant.".into());
        }
        let id = Uuid::new_v4();
        self.payments.push(Payment {
            id,
            invoice_id,
            paid_on,
            amount_cents,
            method: method.trim().into(),
            reference: reference.trim().into(),
            recorded_at: Utc::now().to_rfc3339(),
        });
        if paid_before + amount_cents == invoice.total_cents()
            && let Some(stored) = self
                .invoices
                .iter_mut()
                .find(|stored| stored.id == invoice_id)
        {
            stored.status = InvoiceStatus::Paid;
            stored.paid_at = Some(paid_on);
            stored.updated_at = Utc::now().to_rfc3339();
        }
        self.record_audit(
            "invoice",
            invoice_id,
            "payment_recorded",
            format!("Paiement de {amount_cents} centimes"),
        );
        Ok(id)
    }

    pub fn record_reminder(
        &mut self,
        invoice_id: Uuid,
        sent_on: NaiveDate,
        channel: &str,
        note: &str,
    ) -> Result<Uuid, String> {
        let invoice = self
            .invoice(invoice_id)
            .ok_or_else(|| "Facture introuvable.".to_string())?;
        if !invoice.is_locked() || invoice.status == InvoiceStatus::Paid {
            return Err("Cette facture ne nécessite pas de relance.".into());
        }
        let id = Uuid::new_v4();
        self.reminders.push(CollectionReminder {
            id,
            invoice_id,
            sent_on,
            channel: channel.trim().into(),
            note: note.trim().into(),
            recorded_at: Utc::now().to_rfc3339(),
        });
        self.record_audit(
            "invoice",
            invoice_id,
            "reminder_recorded",
            format!("Relance {} journalisée", channel.trim()),
        );
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_creates_a_half_hour_activity_and_stops() {
        let mut data = AppData::demo();
        data.clients[0].rates.push(crate::Rate {
            id: Uuid::new_v4(),
            label: "Horaire".into(),
            unit: BillingUnit::Hour,
            amount_cents: 10_000,
            is_default: true,
        });
        let project_id = data
            .create_project(data.clients[0].id, "V2", "V2", 100_000, "")
            .unwrap();
        let started = "2026-08-28T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
        data.start_timer(project_id, "Atelier", started).unwrap();
        let stopped = "2026-08-28T10:12:00Z".parse::<DateTime<Utc>>().unwrap();
        let activity_id = data.stop_timer(stopped).unwrap();
        let activity = data
            .activities
            .iter()
            .find(|activity| activity.id == activity_id)
            .unwrap();
        assert_eq!(activity.project_id, Some(project_id));
        assert_eq!(activity.quantity, 0.5);
        assert!(data.running_timer.is_none());
    }

    #[test]
    fn accepted_quote_converts_once_to_an_invoice_draft() {
        let mut data = AppData::demo();
        let date = NaiveDate::from_ymd_opt(2026, 8, 28).unwrap();
        let quote_id = data
            .create_quote(
                data.clients[0].id,
                "Mission",
                2.0,
                InvoiceUnit::Day,
                50_000,
                "",
                date,
                30,
            )
            .unwrap();
        data.update_quote_status(quote_id, QuoteStatus::Accepted)
            .unwrap();
        let invoice_id = data.convert_quote_to_invoice(quote_id, date).unwrap();
        assert_eq!(
            data.invoice(invoice_id).unwrap().status,
            InvoiceStatus::Draft
        );
        assert_eq!(
            data.quotes
                .iter()
                .find(|quote| quote.id == quote_id)
                .unwrap()
                .status,
            QuoteStatus::Converted
        );
        assert!(data.convert_quote_to_invoice(quote_id, date).is_err());
    }

    #[test]
    fn partial_then_full_payment_updates_the_invoice() {
        let mut data = AppData::demo();
        let invoice_id = data.invoices[0].id;
        let total = data.invoice(invoice_id).unwrap().total_cents();
        let date = NaiveDate::from_ymd_opt(2026, 8, 28).unwrap();
        data.record_payment(invoice_id, 100_000, date, "Virement", "P-1")
            .unwrap();
        assert_ne!(
            data.invoice(invoice_id).unwrap().status,
            InvoiceStatus::Paid
        );
        let issue_date = data.invoice(invoice_id).unwrap().issue_date;
        let totals = data.money_totals_for_range(issue_date, issue_date);
        assert_eq!(totals["EUR"].paid_cents, 100_000);
        assert_eq!(totals["EUR"].to_collect_cents, total - 100_000);
        data.record_payment(invoice_id, total - 100_000, date, "Virement", "P-2")
            .unwrap();
        assert_eq!(
            data.invoice(invoice_id).unwrap().status,
            InvoiceStatus::Paid
        );
        assert_eq!(data.invoice_paid_cents(invoice_id), total);
    }
}
