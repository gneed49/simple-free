use chrono::{Datelike, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
    pub address: String,
    pub country: String,
    pub vat_number: String,
    pub currency: String,
    pub payment_terms_days: i32,
    pub invoice_reference: String,
    pub rates: Vec<Rate>,
    pub archived: bool,
}

impl Client {
    pub fn default_rate(&self) -> Option<&Rate> {
        self.rates
            .iter()
            .find(|rate| rate.is_default)
            .or_else(|| self.rates.first())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub id: Uuid,
    pub date: NaiveDate,
    pub client_id: Uuid,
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
pub struct Invoice {
    pub id: Uuid,
    pub number: String,
    pub client_id: Uuid,
    pub issue_date: NaiveDate,
    pub due_date: NaiveDate,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub amount_cents: i64,
    pub currency: String,
    pub status: InvoiceStatus,
    pub paid_at: Option<NaiveDate>,
    pub source_activity_ids: Vec<Uuid>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BusinessProfile {
    pub owner_name: String,
    pub business_name: String,
    pub email: String,
    pub address: String,
    pub registration_number: String,
    pub vat_number: String,
    pub iban: String,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppData {
    pub profile: BusinessProfile,
    pub clients: Vec<Client>,
    pub activities: Vec<ActivityEntry>,
    pub invoices: Vec<Invoice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DashboardTotals {
    pub worked_day_hundredths: i64,
    pub to_invoice_cents: i64,
    pub to_collect_cents: i64,
    pub paid_cents: i64,
}

impl AppData {
    pub fn empty() -> Self {
        Self {
            profile: BusinessProfile {
                owner_name: "Geoffrey".into(),
                business_name: "CODE 49 LLP".into(),
                email: String::new(),
                address: String::new(),
                registration_number: String::new(),
                vat_number: String::new(),
                iban: String::new(),
                currency: "EUR".into(),
            },
            clients: vec![],
            activities: vec![],
            invoices: vec![],
        }
    }

    pub fn demo() -> Self {
        let mut data = Self::empty();
        let mendo_id = Uuid::new_v4();
        let studio_id = Uuid::new_v4();
        data.clients = vec![
            Client {
                id: mendo_id,
                name: "Mendo".into(),
                company_name: "Mendo SAS".into(),
                billing_email: "facturation@mendo.example".into(),
                address: "Paris, France".into(),
                country: "France".into(),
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
                archived: false,
            },
            Client {
                id: studio_id,
                name: "Studio Martin".into(),
                company_name: "Studio Martin SAS".into(),
                billing_email: "hello@studio-martin.example".into(),
                address: "Lyon, France".into(),
                country: "France".into(),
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

        let paid_id = Uuid::new_v4();
        data.invoices = vec![
            Invoice {
                id: Uuid::new_v4(),
                number: "F2026-020".into(),
                client_id: studio_id,
                issue_date: NaiveDate::from_ymd_opt(2026, 8, 12).unwrap(),
                due_date: NaiveDate::from_ymd_opt(2026, 9, 11).unwrap(),
                period_start: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
                period_end: NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
                amount_cents: 240_000,
                currency: "EUR".into(),
                status: InvoiceStatus::Sent,
                paid_at: None,
                source_activity_ids: vec![],
                note: "Conseil design".into(),
            },
            Invoice {
                id: paid_id,
                number: "F2026-019".into(),
                client_id: mendo_id,
                issue_date: NaiveDate::from_ymd_opt(2026, 7, 31).unwrap(),
                due_date: NaiveDate::from_ymd_opt(2026, 8, 30).unwrap(),
                period_start: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
                period_end: NaiveDate::from_ymd_opt(2026, 7, 31).unwrap(),
                amount_cents: 600_000,
                currency: "EUR".into(),
                status: InvoiceStatus::Paid,
                paid_at: NaiveDate::from_ymd_opt(2026, 8, 15),
                source_activity_ids: vec![],
                note: "Mission juillet".into(),
            },
        ];
        data
    }

    pub fn client(&self, id: Uuid) -> Option<&Client> {
        self.clients.iter().find(|client| client.id == id)
    }

    pub fn dashboard_totals(&self) -> DashboardTotals {
        let today = Utc::now().date_naive();
        self.dashboard_totals_for_month(today.year(), today.month())
    }

    pub fn dashboard_totals_for_month(&self, year: i32, month: u32) -> DashboardTotals {
        let start = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month");
        let next = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1).expect("valid month")
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1).expect("valid month")
        };
        self.dashboard_totals_for_range(start, next - Duration::days(1))
    }

    pub fn dashboard_totals_for_range(&self, start: NaiveDate, end: NaiveDate) -> DashboardTotals {
        let month_activities = self
            .activities
            .iter()
            .filter(|entry| entry.date >= start && entry.date <= end);

        let mut worked_day_hundredths = 0_i64;
        let mut to_invoice_cents = 0_i64;
        for entry in month_activities {
            if entry.unit == BillingUnit::Day {
                worked_day_hundredths += (entry.quantity * 100.0).round() as i64;
            }
            if entry.invoice_id.is_none() {
                to_invoice_cents += entry.amount_cents();
            }
        }

        let to_collect_cents = self
            .invoices
            .iter()
            .filter(|invoice| {
                invoice.issue_date >= start
                    && invoice.issue_date <= end
                    && matches!(
                        invoice.status,
                        InvoiceStatus::Issued | InvoiceStatus::Sent | InvoiceStatus::Overdue
                    )
            })
            .map(|invoice| invoice.amount_cents)
            .sum();
        let paid_cents = self
            .invoices
            .iter()
            .filter(|invoice| {
                invoice.issue_date >= start
                    && invoice.issue_date <= end
                    && invoice.status == InvoiceStatus::Paid
            })
            .map(|invoice| invoice.amount_cents)
            .sum();

        DashboardTotals {
            worked_day_hundredths,
            to_invoice_cents,
            to_collect_cents,
            paid_cents,
        }
    }
}

pub fn format_money(cents: i64, currency: &str) -> String {
    let amount = cents as f64 / 100.0;
    let formatted = format!("{amount:.2}");
    let parts = formatted.split('.').collect::<Vec<_>>();
    let grouped = parts[0]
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
    let symbol = if currency == "EUR" { "€" } else { currency };
    format!("{grouped},{} {symbol}", parts[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_activity_amount() {
        let entry = ActivityEntry {
            id: Uuid::nil(),
            date: NaiveDate::from_ymd_opt(2026, 8, 20).unwrap(),
            client_id: Uuid::nil(),
            quantity: 0.5,
            unit: BillingUnit::Day,
            rate_cents: 50_000,
            currency: "EUR".into(),
            note: String::new(),
            invoice_id: None,
        };
        assert_eq!(entry.amount_cents(), 25_000);
    }

    #[test]
    fn computes_current_month_pipeline() {
        let data = AppData::demo();
        let totals = data.dashboard_totals_for_month(2026, 8);
        assert_eq!(totals.worked_day_hundredths, 1_200);
        assert_eq!(totals.to_invoice_cents, 600_000);
        assert_eq!(totals.to_collect_cents, 240_000);
        assert_eq!(totals.paid_cents, 0);

        let quarter = data.dashboard_totals_for_range(
            NaiveDate::from_ymd_opt(2026, 6, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
        );
        assert_eq!(quarter.paid_cents, 600_000);
    }

    #[test]
    fn formats_euro_amounts() {
        assert_eq!(format_money(925_000, "EUR"), "9 250,00 €");
    }
}
