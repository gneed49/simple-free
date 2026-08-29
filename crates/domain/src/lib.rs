pub mod electronic;
pub mod export;
pub mod productivity;
pub mod sync;

pub use electronic::{ElectronicReadiness, build_ubl_xml, electronic_readiness};
pub use sync::{SyncDecision, plan_sync};

pub use productivity::{
    CollectionReminder, Payment, Project, ProjectStatus, Quote, QuoteStatus, RunningTimer,
};

use std::collections::BTreeMap;

use chrono::{Datelike, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillingUnit {
    Day,
    Hour,
}

impl BillingUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "jour",
            Self::Hour => "heure",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Day => "j",
            Self::Hour => "h",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceUnit {
    Day,
    Hour,
    Item,
}

impl InvoiceUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "jour",
            Self::Hour => "heure",
            Self::Item => "forfait",
        }
    }
}

impl From<BillingUnit> for InvoiceUnit {
    fn from(value: BillingUnit) -> Self {
        match value {
            BillingUnit::Day => Self::Day,
            BillingUnit::Hour => Self::Hour,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReportGrouping {
    #[default]
    Daily,
    Weekly,
}

impl ReportGrouping {
    pub fn label(self) -> &'static str {
        match self {
            Self::Daily => "Jour",
            Self::Weekly => "Semaine",
        }
    }

    pub fn filename_label(self) -> &'static str {
        match self {
            Self::Daily => "jour",
            Self::Weekly => "semaine",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceTemplate {
    Classic,
    #[default]
    Modern,
    Compact,
}

impl InvoiceTemplate {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classique",
            Self::Modern => "Moderne",
            Self::Compact => "Compact",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
            Self::Classic => "template-classic",
            Self::Modern => "template-modern",
            Self::Compact => "template-compact",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaxMode {
    #[default]
    Vat,
    Exempt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceStatus {
    Draft,
    Issued,
    Sent,
    Paid,
    Overdue,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceKind {
    #[default]
    Invoice,
    CreditNote,
    Corrective,
}

impl InvoiceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Invoice => "Facture",
            Self::CreditNote => "Avoir",
            Self::Corrective => "Facture rectificative",
        }
    }

    fn number_prefix(self) -> &'static str {
        match self {
            Self::Invoice => "F",
            Self::CreditNote => "A",
            Self::Corrective => "R",
        }
    }
}

impl InvoiceStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Brouillon",
            Self::Issued => "Émise",
            Self::Sent => "Envoyée",
            Self::Paid => "Payée",
            Self::Overdue => "En retard",
            Self::Cancelled => "Annulée",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
            Self::Draft => "status-draft",
            Self::Issued => "status-issued",
            Self::Sent => "status-sent",
            Self::Paid => "status-paid",
            Self::Overdue => "status-overdue",
            Self::Cancelled => "status-cancelled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CustomField {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PostalAddress {
    pub line1: String,
    pub line2: String,
    pub postal_code: String,
    pub city: String,
    pub region: String,
    pub country_code: String,
}

impl PostalAddress {
    pub fn compact(&self) -> String {
        let mut parts = Vec::new();
        if !self.line1.trim().is_empty() {
            parts.push(self.line1.trim().to_string());
        }
        if !self.line2.trim().is_empty() {
            parts.push(self.line2.trim().to_string());
        }
        let city = format!("{} {}", self.postal_code.trim(), self.city.trim())
            .trim()
            .to_string();
        if !city.is_empty() {
            parts.push(city);
        }
        if !self.region.trim().is_empty() {
            parts.push(self.region.trim().to_string());
        }
        if !self.country_code.trim().is_empty() {
            parts.push(self.country_code.trim().to_uppercase());
        }
        parts.join(", ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PartySnapshot {
    pub legal_name: String,
    pub contact_name: String,
    pub legal_form: String,
    pub email: String,
    pub address: PostalAddress,
    pub registration_number: String,
    pub siren: String,
    pub siret: String,
    pub vat_number: String,
    pub iban: String,
    pub bic_swift: String,
    pub custom_fields: Vec<CustomField>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rate {
    pub id: Uuid,
    pub label: String,
    pub unit: BillingUnit,
    pub amount_cents: i64,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Client {
    pub id: Uuid,
    pub name: String,
    pub company_name: String,
    pub billing_email: String,
    pub address: PostalAddress,
    pub billing_address: Option<PostalAddress>,
    pub delivery_address: Option<PostalAddress>,
    pub siren: String,
    pub vat_number: String,
    pub currency: String,
    pub payment_terms_days: i32,
    pub invoice_reference: String,
    pub rates: Vec<Rate>,
    pub custom_fields: Vec<CustomField>,
    pub archived: bool,
}

impl Client {
    pub fn default_rate(&self) -> Option<&Rate> {
        self.rates
            .iter()
            .find(|rate| rate.is_default)
            .or_else(|| self.rates.first())
    }

    pub fn party_snapshot(&self) -> PartySnapshot {
        PartySnapshot {
            legal_name: self.company_name.clone(),
            contact_name: self.name.clone(),
            email: self.billing_email.clone(),
            address: self
                .billing_address
                .clone()
                .unwrap_or_else(|| self.address.clone()),
            siren: self.siren.clone(),
            vat_number: self.vat_number.clone(),
            custom_fields: self.custom_fields.clone(),
            ..PartySnapshot::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub id: Uuid,
    pub date: NaiveDate,
    pub client_id: Uuid,
    #[serde(default)]
    pub project_id: Option<Uuid>,
    pub quantity: f64,
    pub unit: BillingUnit,
    pub rate_cents: i64,
    pub currency: String,
    pub note: String,
    pub invoice_id: Option<Uuid>,
}

impl ActivityEntry {
    pub fn amount_cents(&self) -> i64 {
        (self.quantity * self.rate_cents as f64).round() as i64
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvoiceItem {
    pub id: Uuid,
    pub description: String,
    pub quantity: f64,
    pub unit: InvoiceUnit,
    pub unit_price_cents: i64,
    pub tax_rate_basis_points: i32,
    pub tax_exemption: String,
    pub source_activity_ids: Vec<Uuid>,
}

impl InvoiceItem {
    pub fn subtotal_cents(&self) -> i64 {
        (self.quantity * self.unit_price_cents as f64).round() as i64
    }

    pub fn tax_cents(&self) -> i64 {
        let raw = self.subtotal_cents() * self.tax_rate_basis_points as i64;
        (raw + if raw < 0 { -5_000 } else { 5_000 }) / 10_000
    }

    pub fn total_cents(&self) -> i64 {
        self.subtotal_cents() + self.tax_cents()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LegalTermsSnapshot {
    pub payment_terms_text: String,
    pub early_payment_discount: String,
    pub late_penalty_text: String,
    pub recovery_indemnity_cents: i64,
}

impl LegalTermsSnapshot {
    fn is_empty(&self) -> bool {
        self.payment_terms_text.trim().is_empty()
            && self.early_payment_discount.trim().is_empty()
            && self.late_penalty_text.trim().is_empty()
            && self.recovery_indemnity_cents == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEvent {
    pub id: Uuid,
    pub entity_type: String,
    pub entity_id: Uuid,
    pub action: String,
    pub occurred_at: String,
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Invoice {
    pub id: Uuid,
    pub number: String,
    pub client_id: Uuid,
    pub issuer: PartySnapshot,
    pub customer: PartySnapshot,
    #[serde(default)]
    pub delivery_address: Option<PostalAddress>,
    pub issue_date: NaiveDate,
    pub due_date: NaiveDate,
    pub service_date: NaiveDate,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub currency: String,
    pub status: InvoiceStatus,
    #[serde(default)]
    pub kind: InvoiceKind,
    #[serde(default)]
    pub source_invoice_id: Option<Uuid>,
    #[serde(default)]
    pub correction_reason: String,
    pub paid_at: Option<NaiveDate>,
    pub template: InvoiceTemplate,
    pub items: Vec<InvoiceItem>,
    pub purchase_order: String,
    pub operation_category: String,
    #[serde(default)]
    pub vat_on_debits: bool,
    pub note: String,
    pub custom_fields: Vec<CustomField>,
    #[serde(default)]
    pub terms: LegalTermsSnapshot,
    #[serde(default)]
    pub locked_at: Option<String>,
    pub updated_at: String,
    pub revision_count: u32,
}

impl Invoice {
    pub fn is_locked(&self) -> bool {
        self.status != InvoiceStatus::Draft || self.locked_at.is_some()
    }

    pub fn subtotal_cents(&self) -> i64 {
        self.items.iter().map(InvoiceItem::subtotal_cents).sum()
    }

    pub fn tax_cents(&self) -> i64 {
        self.items.iter().map(InvoiceItem::tax_cents).sum()
    }

    pub fn total_cents(&self) -> i64 {
        self.items.iter().map(InvoiceItem::total_cents).sum()
    }

    pub fn source_activity_ids(&self) -> Vec<Uuid> {
        self.items
            .iter()
            .flat_map(|item| item.source_activity_ids.iter().copied())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BusinessProfile {
    pub owner_name: String,
    pub business_name: String,
    pub legal_form: String,
    pub email: String,
    pub address: PostalAddress,
    pub registration_number: String,
    pub siren: String,
    pub siret: String,
    pub vat_number: String,
    pub iban: String,
    pub bic_swift: String,
    pub currency: String,
    pub tax_mode: TaxMode,
    #[serde(default)]
    pub vat_on_debits: bool,
    pub default_tax_rate_basis_points: i32,
    pub vat_exemption_text: String,
    pub early_payment_discount: String,
    pub late_penalty_text: String,
    pub recovery_indemnity_cents: i64,
    pub payment_terms_text: String,
    pub default_invoice_template: InvoiceTemplate,
    pub custom_fields: Vec<CustomField>,
}

impl BusinessProfile {
    pub fn party_snapshot(&self) -> PartySnapshot {
        PartySnapshot {
            legal_name: self.business_name.clone(),
            contact_name: self.owner_name.clone(),
            legal_form: self.legal_form.clone(),
            email: self.email.clone(),
            address: self.address.clone(),
            registration_number: self.registration_number.clone(),
            siren: self.siren.clone(),
            siret: self.siret.clone(),
            vat_number: self.vat_number.clone(),
            iban: self.iban.clone(),
            bic_swift: self.bic_swift.clone(),
            custom_fields: self.custom_fields.clone(),
        }
    }

    pub fn legal_terms_snapshot(&self) -> LegalTermsSnapshot {
        LegalTermsSnapshot {
            payment_terms_text: self.payment_terms_text.clone(),
            early_payment_discount: self.early_payment_discount.clone(),
            late_penalty_text: self.late_penalty_text.clone(),
            recovery_indemnity_cents: self.recovery_indemnity_cents,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppData {
    pub profile: BusinessProfile,
    pub clients: Vec<Client>,
    pub activities: Vec<ActivityEntry>,
    pub invoices: Vec<Invoice>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub quotes: Vec<Quote>,
    #[serde(default)]
    pub payments: Vec<Payment>,
    #[serde(default)]
    pub reminders: Vec<CollectionReminder>,
    #[serde(default)]
    pub running_timer: Option<RunningTimer>,
    #[serde(default)]
    pub audit_events: Vec<AuditEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ActivityTotals {
    pub worked_days: f64,
    pub worked_hours: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CurrencyTotals {
    pub to_invoice_cents: i64,
    pub invoiced_cents: i64,
    pub to_collect_cents: i64,
    pub paid_cents: i64,
    pub overdue_cents: i64,
}

impl AppData {
    pub fn empty() -> Self {
        Self {
            profile: BusinessProfile {
                owner_name: String::new(),
                business_name: String::new(),
                legal_form: String::new(),
                email: String::new(),
                address: PostalAddress {
                    country_code: "FR".into(),
                    ..PostalAddress::default()
                },
                registration_number: String::new(),
                siren: String::new(),
                siret: String::new(),
                vat_number: String::new(),
                iban: String::new(),
                bic_swift: String::new(),
                currency: "EUR".into(),
                tax_mode: TaxMode::Exempt,
                vat_on_debits: false,
                default_tax_rate_basis_points: 2_000,
                vat_exemption_text: "TVA non applicable, art. 293 B du CGI".into(),
                early_payment_discount: "Pas d’escompte pour paiement anticipé".into(),
                late_penalty_text: "Pénalités exigibles au taux légal en vigueur".into(),
                recovery_indemnity_cents: 4_000,
                payment_terms_text: "Paiement par virement à l’échéance".into(),
                default_invoice_template: InvoiceTemplate::Modern,
                custom_fields: vec![],
            },
            clients: vec![],
            activities: vec![],
            invoices: vec![],
            projects: vec![],
            quotes: vec![],
            payments: vec![],
            reminders: vec![],
            running_timer: None,
            audit_events: vec![],
        }
    }

    pub fn demo() -> Self {
        let mut data = Self::empty();
        data.profile.owner_name = "Camille".into();
        data.profile.business_name = "Studio Exemple".into();
        data.profile.legal_form = "Micro-entreprise".into();
        let mendo_id = Uuid::new_v4();
        let studio_id = Uuid::new_v4();
        let address = |city: &str| PostalAddress {
            city: city.into(),
            country_code: "FR".into(),
            ..PostalAddress::default()
        };
        data.clients = vec![
            Client {
                id: mendo_id,
                name: "Mendo".into(),
                company_name: "Mendo SAS".into(),
                billing_email: "facturation@mendo.example".into(),
                address: address("Paris"),
                billing_address: None,
                delivery_address: None,
                siren: "123456789".into(),
                vat_number: "FR00000000000".into(),
                currency: "EUR".into(),
                payment_terms_days: 30,
                invoice_reference: "Mission produit".into(),
                rates: vec![Rate {
                    id: Uuid::new_v4(),
                    label: "TJM principal".into(),
                    unit: BillingUnit::Day,
                    amount_cents: 50_000,
                    is_default: true,
                }],
                custom_fields: vec![],
                archived: false,
            },
            Client {
                id: studio_id,
                name: "Studio Martin".into(),
                company_name: "Studio Martin SAS".into(),
                billing_email: "hello@studio-martin.example".into(),
                address: address("Lyon"),
                billing_address: None,
                delivery_address: None,
                siren: "987654321".into(),
                vat_number: String::new(),
                currency: "EUR".into(),
                payment_terms_days: 30,
                invoice_reference: String::new(),
                rates: vec![Rate {
                    id: Uuid::new_v4(),
                    label: "Taux horaire".into(),
                    unit: BillingUnit::Hour,
                    amount_cents: 8_000,
                    is_default: true,
                }],
                custom_fields: vec![],
                archived: false,
            },
        ];

        let worked_days = [3_u32, 4, 5, 6, 10, 11, 12, 13, 14, 17, 18, 19, 20];
        data.activities = worked_days
            .into_iter()
            .map(|day| ActivityEntry {
                id: Uuid::new_v4(),
                date: NaiveDate::from_ymd_opt(2026, 8, day).expect("valid demo date"),
                client_id: mendo_id,
                project_id: None,
                quantity: if day == 5 || day == 14 { 0.5 } else { 1.0 },
                unit: BillingUnit::Day,
                rate_cents: 50_000,
                currency: "EUR".into(),
                note: if day == 20 {
                    "Atelier produit".into()
                } else {
                    "Mission freelance".into()
                },
                invoice_id: None,
            })
            .collect();

        let now = Utc::now().to_rfc3339();
        let make_invoice = |id: Uuid,
                            number: &str,
                            client: &Client,
                            issue_date: NaiveDate,
                            status: InvoiceStatus,
                            amount: i64,
                            description: &str| Invoice {
            id,
            number: number.into(),
            client_id: client.id,
            issuer: data.profile.party_snapshot(),
            customer: client.party_snapshot(),
            delivery_address: client.delivery_address.clone(),
            issue_date,
            due_date: issue_date + Duration::days(30),
            service_date: issue_date,
            period_start: NaiveDate::from_ymd_opt(issue_date.year(), issue_date.month(), 1)
                .unwrap(),
            period_end: issue_date,
            currency: client.currency.clone(),
            status,
            kind: InvoiceKind::Invoice,
            source_invoice_id: None,
            correction_reason: String::new(),
            paid_at: (status == InvoiceStatus::Paid).then_some(issue_date),
            template: InvoiceTemplate::Modern,
            items: vec![InvoiceItem {
                id: Uuid::new_v4(),
                description: description.into(),
                quantity: 1.0,
                unit: InvoiceUnit::Item,
                unit_price_cents: amount,
                tax_rate_basis_points: 0,
                tax_exemption: data.profile.vat_exemption_text.clone(),
                source_activity_ids: vec![],
            }],
            purchase_order: client.invoice_reference.clone(),
            operation_category: "Prestation de services".into(),
            vat_on_debits: data.profile.vat_on_debits,
            note: String::new(),
            custom_fields: vec![],
            terms: data.profile.legal_terms_snapshot(),
            locked_at: (status != InvoiceStatus::Draft).then_some(now.clone()),
            updated_at: now.clone(),
            revision_count: 0,
        };
        data.invoices = vec![
            make_invoice(
                Uuid::new_v4(),
                "F2026-020",
                &data.clients[1],
                NaiveDate::from_ymd_opt(2026, 8, 12).unwrap(),
                InvoiceStatus::Sent,
                240_000,
                "Conseil design",
            ),
            make_invoice(
                Uuid::new_v4(),
                "F2026-019",
                &data.clients[0],
                NaiveDate::from_ymd_opt(2026, 7, 31).unwrap(),
                InvoiceStatus::Paid,
                600_000,
                "Mission juillet",
            ),
        ];
        data
    }

    pub fn client(&self, id: Uuid) -> Option<&Client> {
        self.clients.iter().find(|client| client.id == id)
    }

    pub fn invoice(&self, id: Uuid) -> Option<&Invoice> {
        self.invoices.iter().find(|invoice| invoice.id == id)
    }

    pub fn activity_totals_for_range(&self, start: NaiveDate, end: NaiveDate) -> ActivityTotals {
        self.activities
            .iter()
            .filter(|entry| entry.date >= start && entry.date <= end)
            .fold(ActivityTotals::default(), |mut totals, entry| {
                match entry.unit {
                    BillingUnit::Day => totals.worked_days += entry.quantity,
                    BillingUnit::Hour => totals.worked_hours += entry.quantity,
                }
                totals
            })
    }

    pub fn money_totals_for_range(
        &self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> BTreeMap<String, CurrencyTotals> {
        let mut totals = BTreeMap::<String, CurrencyTotals>::new();
        for entry in self
            .activities
            .iter()
            .filter(|entry| entry.date >= start && entry.date <= end && entry.invoice_id.is_none())
        {
            totals
                .entry(entry.currency.clone())
                .or_default()
                .to_invoice_cents += entry.amount_cents();
        }
        for invoice in self
            .invoices
            .iter()
            .filter(|invoice| invoice.issue_date >= start && invoice.issue_date <= end)
        {
            let value = totals.entry(invoice.currency.clone()).or_default();
            if !matches!(
                invoice.status,
                InvoiceStatus::Draft | InvoiceStatus::Cancelled
            ) {
                value.invoiced_cents += invoice.total_cents();
            }
            let recorded_paid = self.invoice_paid_cents(invoice.id);
            let paid = if invoice.status == InvoiceStatus::Paid && recorded_paid == 0 {
                invoice.total_cents()
            } else {
                recorded_paid
            };
            value.paid_cents += paid;
            let remaining = (invoice.total_cents() - paid).max(0);
            match invoice.status {
                InvoiceStatus::Issued | InvoiceStatus::Sent => {
                    value.to_collect_cents += remaining;
                }
                InvoiceStatus::Overdue => {
                    value.to_collect_cents += remaining;
                    value.overdue_cents += remaining;
                }
                _ => {}
            }
        }
        totals
    }

    pub fn month_bounds(year: i32, month: u32) -> (NaiveDate, NaiveDate) {
        let start = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month");
        let next = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1).expect("valid month")
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1).expect("valid month")
        };
        (start, next - Duration::days(1))
    }

    pub fn next_invoice_number(&self, date: NaiveDate) -> String {
        self.next_document_number(InvoiceKind::Invoice, date)
    }

    pub fn next_document_number(&self, kind: InvoiceKind, date: NaiveDate) -> String {
        let prefix = format!("{}{}-", kind.number_prefix(), date.year());
        let next = self
            .invoices
            .iter()
            .filter_map(|invoice| invoice.number.strip_prefix(&prefix))
            .filter_map(|suffix| suffix.parse::<u32>().ok())
            .max()
            .unwrap_or_default()
            + 1;
        format!("{prefix}{next:03}")
    }

    pub fn normalize_v2(&mut self) {
        let terms = self.profile.legal_terms_snapshot();
        for invoice in &mut self.invoices {
            if invoice.terms.is_empty() {
                invoice.terms = terms.clone();
            }
            if invoice.status != InvoiceStatus::Draft && invoice.locked_at.is_none() {
                invoice.locked_at = Some(invoice.updated_at.clone());
            }
        }
    }

    pub fn record_audit(
        &mut self,
        entity_type: &str,
        entity_id: Uuid,
        action: &str,
        details: impl Into<String>,
    ) {
        self.audit_events.push(AuditEvent {
            id: Uuid::new_v4(),
            entity_type: entity_type.into(),
            entity_id,
            action: action.into(),
            occurred_at: Utc::now().to_rfc3339(),
            details: details.into(),
        });
        if self.audit_events.len() > 2_000 {
            let excess = self.audit_events.len() - 2_000;
            self.audit_events.drain(..excess);
        }
    }

    pub fn issue_invoice(&mut self, invoice_id: Uuid) -> Result<(), String> {
        let position = self
            .invoices
            .iter()
            .position(|invoice| invoice.id == invoice_id)
            .ok_or_else(|| "Document introuvable.".to_string())?;
        let candidate = &self.invoices[position];
        if candidate.is_locked() {
            return Err("Ce document est déjà émis et verrouillé.".into());
        }
        if candidate.number.trim().is_empty() || candidate.items.is_empty() {
            return Err("Un numéro et au moins une ligne sont obligatoires.".into());
        }
        if candidate.issue_date > candidate.due_date {
            return Err("L’échéance ne peut pas précéder la date d’émission.".into());
        }
        if candidate.items.iter().any(|item| {
            item.description.trim().is_empty() || !item.quantity.is_finite() || item.quantity <= 0.0
        }) {
            return Err("Chaque ligne doit avoir une description et une quantité positive.".into());
        }
        match candidate.kind {
            InvoiceKind::CreditNote if candidate.total_cents() >= 0 => {
                return Err("Le total d’un avoir doit être négatif.".into());
            }
            InvoiceKind::Invoice | InvoiceKind::Corrective if candidate.total_cents() <= 0 => {
                return Err("Le total d’une facture doit être positif.".into());
            }
            _ => {}
        }
        if self.invoices.iter().any(|invoice| {
            invoice.id != invoice_id
                && invoice.status != InvoiceStatus::Draft
                && invoice.number == candidate.number
        }) {
            return Err("Ce numéro a déjà été émis.".into());
        }

        let issuer = self.profile.party_snapshot();
        if issuer.legal_name.trim().is_empty()
            || issuer.address.line1.trim().is_empty()
            || issuer.address.postal_code.trim().is_empty()
            || issuer.address.city.trim().is_empty()
            || (issuer.registration_number.trim().is_empty()
                && issuer.siren.trim().is_empty()
                && issuer.siret.trim().is_empty())
        {
            return Err("Complète l’adresse et l’immatriculation de ton entreprise dans les réglages avant l’émission.".into());
        }
        let client = self
            .client(candidate.client_id)
            .cloned()
            .ok_or_else(|| "Le client associé est introuvable.".to_string())?;
        let customer = client.party_snapshot();
        if customer.legal_name.trim().is_empty()
            || customer.address.line1.trim().is_empty()
            || customer.address.postal_code.trim().is_empty()
            || customer.address.city.trim().is_empty()
        {
            return Err("Complète la raison sociale et l’adresse de facturation du client avant l’émission.".into());
        }

        let now = Utc::now().to_rfc3339();
        let terms = self.profile.legal_terms_snapshot();
        let vat_on_debits = self.profile.vat_on_debits;
        let number = candidate.number.clone();
        let kind = candidate.kind;
        let invoice = &mut self.invoices[position];
        invoice.issuer = issuer;
        invoice.customer = customer;
        invoice.delivery_address = client.delivery_address;
        invoice.terms = terms;
        invoice.vat_on_debits = vat_on_debits;
        invoice.status = InvoiceStatus::Issued;
        invoice.locked_at = Some(now.clone());
        invoice.updated_at = now;
        self.record_audit(
            "invoice",
            invoice_id,
            "issued",
            format!("{} {} émis et verrouillé", kind.label(), number),
        );
        Ok(())
    }

    pub fn update_invoice_status(
        &mut self,
        invoice_id: Uuid,
        status: InvoiceStatus,
        date: NaiveDate,
    ) -> Result<(), String> {
        let invoice = self
            .invoices
            .iter_mut()
            .find(|invoice| invoice.id == invoice_id)
            .ok_or_else(|| "Document introuvable.".to_string())?;
        let allowed = matches!(
            (invoice.status, status),
            (InvoiceStatus::Issued, InvoiceStatus::Sent)
                | (InvoiceStatus::Issued, InvoiceStatus::Paid)
                | (InvoiceStatus::Issued, InvoiceStatus::Overdue)
                | (InvoiceStatus::Sent, InvoiceStatus::Paid)
                | (InvoiceStatus::Sent, InvoiceStatus::Overdue)
                | (InvoiceStatus::Overdue, InvoiceStatus::Paid)
                | (InvoiceStatus::Overdue, InvoiceStatus::Sent)
        );
        if !allowed {
            return Err(format!(
                "Transition de statut non autorisée : {} → {}.",
                invoice.status.label(),
                status.label()
            ));
        }
        let previous = invoice.status;
        invoice.status = status;
        invoice.paid_at = (status == InvoiceStatus::Paid).then_some(date);
        invoice.updated_at = Utc::now().to_rfc3339();
        self.record_audit(
            "invoice",
            invoice_id,
            "status_changed",
            format!("{} → {}", previous.label(), status.label()),
        );
        Ok(())
    }

    pub fn create_credit_note_draft(
        &mut self,
        source_id: Uuid,
        reason: &str,
        date: NaiveDate,
    ) -> Result<Uuid, String> {
        let source = self
            .invoice(source_id)
            .cloned()
            .ok_or_else(|| "Facture source introuvable.".to_string())?;
        if !source.is_locked() || source.kind == InvoiceKind::CreditNote {
            return Err("Un avoir ne peut être créé que depuis une facture émise.".into());
        }
        if self.invoices.iter().any(|invoice| {
            invoice.kind == InvoiceKind::CreditNote
                && invoice.source_invoice_id == Some(source_id)
                && invoice.status != InvoiceStatus::Cancelled
        }) {
            return Err("Un avoir intégral existe déjà pour cette facture.".into());
        }
        let id = Uuid::new_v4();
        let now = Utc::now().to_rfc3339();
        let number = self.next_document_number(InvoiceKind::CreditNote, date);
        let source_number = source.number.clone();
        let items = source
            .items
            .iter()
            .cloned()
            .map(|mut item| {
                item.id = Uuid::new_v4();
                item.unit_price_cents = -item.unit_price_cents;
                item.source_activity_ids.clear();
                item
            })
            .collect();
        self.invoices.insert(
            0,
            Invoice {
                id,
                number,
                client_id: source.client_id,
                issuer: source.issuer,
                customer: source.customer,
                delivery_address: source.delivery_address,
                issue_date: date,
                due_date: date,
                service_date: source.service_date,
                period_start: source.period_start,
                period_end: source.period_end,
                currency: source.currency,
                status: InvoiceStatus::Draft,
                kind: InvoiceKind::CreditNote,
                source_invoice_id: Some(source_id),
                correction_reason: reason.trim().to_string(),
                paid_at: None,
                template: source.template,
                items,
                purchase_order: format!("Avoir sur {source_number}"),
                operation_category: "Avoir".into(),
                vat_on_debits: source.vat_on_debits,
                note: reason.trim().to_string(),
                custom_fields: source.custom_fields,
                terms: source.terms,
                locked_at: None,
                updated_at: now,
                revision_count: 0,
            },
        );
        self.record_audit(
            "invoice",
            id,
            "credit_note_created",
            format!("Avoir brouillon créé pour {source_number}"),
        );
        Ok(id)
    }

    pub fn create_corrective_invoice_draft(
        &mut self,
        source_id: Uuid,
        reason: &str,
        date: NaiveDate,
    ) -> Result<Uuid, String> {
        let source = self
            .invoice(source_id)
            .cloned()
            .ok_or_else(|| "Facture source introuvable.".to_string())?;
        if !source.is_locked() || source.kind == InvoiceKind::CreditNote {
            return Err(
                "Une rectificative ne peut être créée que depuis une facture émise.".into(),
            );
        }
        let id = Uuid::new_v4();
        let now = Utc::now().to_rfc3339();
        let number = self.next_document_number(InvoiceKind::Corrective, date);
        let source_number = source.number.clone();
        let payment_delay = (source.due_date - source.issue_date).num_days().max(0);
        let items = source
            .items
            .iter()
            .cloned()
            .map(|mut item| {
                item.id = Uuid::new_v4();
                item.source_activity_ids.clear();
                item
            })
            .collect();
        self.invoices.insert(
            0,
            Invoice {
                id,
                number,
                client_id: source.client_id,
                issuer: source.issuer,
                customer: source.customer,
                delivery_address: source.delivery_address,
                issue_date: date,
                due_date: date + Duration::days(payment_delay),
                service_date: source.service_date,
                period_start: source.period_start,
                period_end: source.period_end,
                currency: source.currency,
                status: InvoiceStatus::Draft,
                kind: InvoiceKind::Corrective,
                source_invoice_id: Some(source_id),
                correction_reason: reason.trim().to_string(),
                paid_at: None,
                template: source.template,
                items,
                purchase_order: format!("Rectificative de {source_number}"),
                operation_category: "Facture rectificative".into(),
                vat_on_debits: source.vat_on_debits,
                note: reason.trim().to_string(),
                custom_fields: source.custom_fields,
                terms: source.terms,
                locked_at: None,
                updated_at: now,
                revision_count: 0,
            },
        );
        self.record_audit(
            "invoice",
            id,
            "corrective_invoice_created",
            format!("Rectificative brouillon créée pour {source_number}"),
        );
        Ok(id)
    }

    pub fn can_delete_client(&self, client_id: Uuid) -> bool {
        !self
            .activities
            .iter()
            .any(|entry| entry.client_id == client_id)
            && !self
                .invoices
                .iter()
                .any(|invoice| invoice.client_id == client_id)
    }

    pub fn delete_client(&mut self, client_id: Uuid) -> Result<(), String> {
        if !self.clients.iter().any(|client| client.id == client_id) {
            return Err("Client introuvable.".into());
        }
        if !self.can_delete_client(client_id) {
            return Err("Suppression refusée : client référencé.".into());
        }
        self.clients.retain(|client| client.id != client_id);
        Ok(())
    }

    pub fn delete_activity(&mut self, activity_id: Uuid) -> Result<(), String> {
        let Some(activity) = self.activities.iter().find(|entry| entry.id == activity_id) else {
            return Err("Activité introuvable.".into());
        };
        if activity.invoice_id.is_some() {
            return Err("Une activité facturée ne peut pas être supprimée.".into());
        }
        self.activities.retain(|entry| entry.id != activity_id);
        Ok(())
    }
}

pub fn validate_activity_entry(
    existing: &[ActivityEntry],
    candidate: &ActivityEntry,
    replacing: Option<Uuid>,
) -> Result<(), String> {
    if !candidate.quantity.is_finite() || candidate.quantity <= 0.0 {
        return Err("La quantité doit être positive.".into());
    }
    match candidate.unit {
        BillingUnit::Day => {
            if (candidate.quantity - 0.5).abs() > 0.001 && (candidate.quantity - 1.0).abs() > 0.001
            {
                return Err("Une activité en jours vaut 0,5 ou 1 jour.".into());
            }
            let used = existing
                .iter()
                .filter(|entry| {
                    entry.date == candidate.date
                        && entry.unit == BillingUnit::Day
                        && replacing != Some(entry.id)
                })
                .map(|entry| entry.quantity)
                .sum::<f64>();
            if used + candidate.quantity > 1.001 {
                return Err(
                    "Le total des activités en jours ne peut pas dépasser 1 par date.".into(),
                );
            }
        }
        BillingUnit::Hour => {
            let doubled = candidate.quantity * 2.0;
            if (doubled - doubled.round()).abs() > 0.001 {
                return Err("Les heures doivent être saisies par demi-heures.".into());
            }
            let used = existing
                .iter()
                .filter(|entry| {
                    entry.date == candidate.date
                        && entry.unit == BillingUnit::Hour
                        && replacing != Some(entry.id)
                })
                .map(|entry| entry.quantity)
                .sum::<f64>();
            if used + candidate.quantity > 24.001 {
                return Err(
                    "Le total des activités en heures ne peut pas dépasser 24 par date.".into(),
                );
            }
        }
    }
    if candidate.rate_cents <= 0 {
        return Err("Le tarif doit être positif.".into());
    }
    Ok(())
}

pub fn format_money(cents: i64, currency: &str) -> String {
    let negative = cents < 0;
    let absolute = cents.unsigned_abs();
    let integer = absolute / 100;
    let decimal = absolute % 100;
    let grouped = integer
        .to_string()
        .chars()
        .rev()
        .collect::<Vec<_>>()
        .chunks(3)
        .map(|chunk| chunk.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .rev()
        .collect::<String>();
    let symbol = match currency {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "JPY" => "¥",
        _ => currency,
    };
    format!(
        "{}{grouped},{decimal:02} {symbol}",
        if negative { "-" } else { "" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(date: NaiveDate, quantity: f64, unit: BillingUnit) -> ActivityEntry {
        ActivityEntry {
            id: Uuid::new_v4(),
            date,
            client_id: Uuid::nil(),
            project_id: None,
            quantity,
            unit,
            rate_cents: 50_000,
            currency: "EUR".into(),
            note: String::new(),
            invoice_id: None,
        }
    }

    fn make_legally_complete(data: &mut AppData) {
        data.profile.address.line1 = "1 rue du Test".into();
        data.profile.address.postal_code = "75001".into();
        data.profile.address.city = "Paris".into();
        data.profile.siren = "123456789".into();
        for client in &mut data.clients {
            client.address.line1 = "2 avenue Client".into();
            client.address.postal_code = "69001".into();
            client.address.city = "Lyon".into();
        }
    }

    #[test]
    fn validates_day_ceiling_and_half_hours() {
        let date = NaiveDate::from_ymd_opt(2026, 8, 20).unwrap();
        let first = activity(date, 0.5, BillingUnit::Day);
        assert!(validate_activity_entry(&[], &first, None).is_ok());
        assert!(
            validate_activity_entry(&[first], &activity(date, 1.0, BillingUnit::Day), None)
                .is_err()
        );
        assert!(
            validate_activity_entry(&[], &activity(date, 1.25, BillingUnit::Hour), None).is_err()
        );
        assert!(
            validate_activity_entry(&[], &activity(date, 1.5, BillingUnit::Hour), None).is_ok()
        );
        assert!(
            validate_activity_entry(&[], &activity(date, 24.0, BillingUnit::Hour), None).is_ok()
        );
        assert!(
            validate_activity_entry(&[], &activity(date, 24.5, BillingUnit::Hour), None).is_err()
        );
        let first_hours = activity(date, 23.5, BillingUnit::Hour);
        assert!(
            validate_activity_entry(
                &[first_hours],
                &activity(date, 1.0, BillingUnit::Hour),
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn deletes_only_unbilled_activities() {
        let mut data = AppData::demo();
        let free_id = data.activities[0].id;
        assert!(data.delete_activity(free_id).is_ok());
        assert!(data.activities.iter().all(|entry| entry.id != free_id));

        let invoice_id = data.invoices[0].id;
        let mut billed = activity(
            NaiveDate::from_ymd_opt(2026, 8, 22).unwrap(),
            0.5,
            BillingUnit::Day,
        );
        billed.invoice_id = Some(invoice_id);
        let billed_id = billed.id;
        data.activities.push(billed);
        assert_eq!(
            data.delete_activity(billed_id),
            Err("Une activité facturée ne peut pas être supprimée.".into())
        );
        assert!(data.activities.iter().any(|entry| entry.id == billed_id));
    }

    #[test]
    fn deletes_only_unreferenced_clients() {
        let mut data = AppData::demo();
        let referenced_id = data.clients[0].id;
        assert_eq!(
            data.delete_client(referenced_id),
            Err("Suppression refusée : client référencé.".into())
        );

        let mut unused = data.clients[0].clone();
        unused.id = Uuid::new_v4();
        unused.company_name = "Client sans référence".into();
        let unused_id = unused.id;
        data.clients.push(unused);
        assert!(data.delete_client(unused_id).is_ok());
        assert!(data.clients.iter().all(|client| client.id != unused_id));
    }

    #[test]
    fn calculates_invoice_tax_from_lines() {
        let item = InvoiceItem {
            id: Uuid::nil(),
            description: "Conseil".into(),
            quantity: 2.0,
            unit: InvoiceUnit::Day,
            unit_price_cents: 50_000,
            tax_rate_basis_points: 2_000,
            tax_exemption: String::new(),
            source_activity_ids: vec![],
        };
        assert_eq!(item.subtotal_cents(), 100_000);
        assert_eq!(item.tax_cents(), 20_000);
        assert_eq!(item.total_cents(), 120_000);

        let mut credit = item;
        credit.unit_price_cents = -50_000;
        assert_eq!(credit.subtotal_cents(), -100_000);
        assert_eq!(credit.tax_cents(), -20_000);
        assert_eq!(credit.total_cents(), -120_000);
    }

    #[test]
    fn keeps_money_totals_separate_by_currency() {
        let mut data = AppData::empty();
        let date = NaiveDate::from_ymd_opt(2026, 8, 20).unwrap();
        let mut eur = activity(date, 1.0, BillingUnit::Day);
        eur.currency = "EUR".into();
        let mut usd = activity(date, 1.0, BillingUnit::Day);
        usd.currency = "USD".into();
        data.activities = vec![eur, usd];
        let totals = data.money_totals_for_range(date, date);
        assert_eq!(totals["EUR"].to_invoice_cents, 50_000);
        assert_eq!(totals["USD"].to_invoice_cents, 50_000);
    }

    #[test]
    fn formats_euro_amounts() {
        assert_eq!(format_money(925_000, "EUR"), "9 250,00 €");
    }

    #[test]
    fn issued_invoice_is_locked_with_frozen_legal_terms_and_audit() {
        let mut data = AppData::demo();
        make_legally_complete(&mut data);
        let mut draft = data.invoices[0].clone();
        draft.id = Uuid::new_v4();
        draft.number = "F2026-021".into();
        draft.status = InvoiceStatus::Draft;
        draft.locked_at = None;
        draft.terms = LegalTermsSnapshot::default();
        let id = draft.id;
        data.invoices.push(draft);

        data.issue_invoice(id).expect("issue valid draft");
        let issued = data.invoice(id).expect("issued invoice");
        assert!(issued.is_locked());
        assert_eq!(issued.status, InvoiceStatus::Issued);
        assert_eq!(
            issued.terms.payment_terms_text,
            data.profile.payment_terms_text
        );
        assert_eq!(
            data.issue_invoice(id),
            Err("Ce document est déjà émis et verrouillé.".into())
        );
        assert!(
            data.audit_events
                .iter()
                .any(|event| event.entity_id == id && event.action == "issued")
        );
    }

    #[test]
    fn credit_note_is_negative_linked_and_cannot_be_duplicated() {
        let mut data = AppData::demo();
        let source_id = data.invoices[0].id;
        let date = NaiveDate::from_ymd_opt(2026, 8, 27).unwrap();
        let credit_id = data
            .create_credit_note_draft(source_id, "Erreur de montant", date)
            .expect("create credit note");
        let credit = data.invoice(credit_id).expect("credit note");
        assert_eq!(credit.kind, InvoiceKind::CreditNote);
        assert_eq!(credit.source_invoice_id, Some(source_id));
        assert!(credit.total_cents() < 0);
        assert!(credit.number.starts_with("A2026-"));
        assert_eq!(
            data.create_credit_note_draft(source_id, "Doublon", date),
            Err("Un avoir intégral existe déjà pour cette facture.".into())
        );
    }

    #[test]
    fn corrective_invoice_is_a_new_editable_linked_document() {
        let mut data = AppData::demo();
        let source_id = data.invoices[0].id;
        let date = NaiveDate::from_ymd_opt(2026, 8, 27).unwrap();
        let corrective_id = data
            .create_corrective_invoice_draft(source_id, "Adresse client corrigée", date)
            .expect("create corrective invoice");
        let corrective = data.invoice(corrective_id).expect("corrective invoice");
        assert_eq!(corrective.kind, InvoiceKind::Corrective);
        assert_eq!(corrective.source_invoice_id, Some(source_id));
        assert_eq!(corrective.status, InvoiceStatus::Draft);
        assert!(!corrective.is_locked());
        assert!(corrective.total_cents() > 0);
        assert!(corrective.number.starts_with("R2026-"));
    }

    #[test]
    fn status_changes_follow_the_accounting_state_machine() {
        let mut data = AppData::demo();
        let id = data.invoices[0].id;
        let date = NaiveDate::from_ymd_opt(2026, 8, 27).unwrap();
        assert_eq!(data.invoices[0].status, InvoiceStatus::Sent);
        data.update_invoice_status(id, InvoiceStatus::Paid, date)
            .expect("mark as paid");
        assert_eq!(data.invoice(id).unwrap().paid_at, Some(date));
        assert!(
            data.update_invoice_status(id, InvoiceStatus::Draft, date)
                .is_err()
        );
    }
}
