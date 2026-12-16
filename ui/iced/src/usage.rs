use std::collections::BTreeMap;
use weft_store::UsageRecord;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Period {
    Today,
    Week,
    #[default]
    Month,
    All,
}
#[derive(Debug, Clone)]
pub enum Filter {
    Period(Period),
    Project(Option<String>),
    Model(Option<String>),
}

#[derive(Default)]
pub struct Usage {
    pub period: Period,
    pub model: Option<String>,
    pub project: Option<String>,
    pub totals: Totals,
    pub models: BTreeMap<String, Totals>,
    pub projects: BTreeMap<String, Totals>,
    pub recent: Vec<usize>,
    pub model_choices: Vec<String>,
    pub project_choices: Vec<String>,
    pub month_spent: u64,
    pub budget: Option<u64>,
}
#[derive(Default)]
pub struct Totals {
    pub count: usize,
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cost: Option<u64>,
    pub unknown: usize,
}

impl Totals {
    fn add(&mut self, row: &UsageRecord) {
        self.count += 1;
        for (total, n) in [
            (&mut self.input, row.input_tokens),
            (&mut self.output, row.output_tokens),
            (&mut self.cost, row.cost_micro_usd),
        ] {
            if let Some(n) = n {
                *total = Some(total.unwrap_or_default().saturating_add(n));
            }
        }
        if row.cost_micro_usd.is_none() {
            self.unknown += 1;
        }
    }
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
impl Usage {
    pub fn load(&mut self, rows: &[UsageRecord], month_start: u64, budget: Option<u64>) {
        self.budget = budget;
        self.month_spent = rows
            .iter()
            .filter(|r| r.at >= month_start && r.status == "ok")
            .filter_map(|r| r.cost_micro_usd)
            .fold(0, u64::saturating_add);
        for (values, selected, choices) in [
            (
                rows.iter()
                    .map(|r| r.model.as_str())
                    .collect::<std::collections::BTreeSet<_>>(),
                &mut self.model,
                &mut self.model_choices,
            ),
            (
                rows.iter()
                    .map(|r| r.project.as_str())
                    .filter(|v| !v.is_empty())
                    .collect(),
                &mut self.project,
                &mut self.project_choices,
            ),
        ] {
            if selected
                .as_ref()
                .is_some_and(|s| !values.contains(s.as_str()))
            {
                *selected = None;
            }
            *choices = values.into_iter().map(str::to_owned).collect();
        }
        self.rebuild(rows, now());
    }
    pub fn filter(&mut self, filter: Filter, rows: &[UsageRecord]) {
        match filter {
            Filter::Model(v) => self.model = v,
            Filter::Project(v) => self.project = v,
            Filter::Period(p) => self.period = p,
        }
        self.rebuild(rows, now());
    }
    fn rebuild(&mut self, rows: &[UsageRecord], now: u64) {
        let day = 86400;
        let from = match self.period {
            Period::Today => now - now % day,
            Period::Week => now.saturating_sub(7 * day),
            Period::Month => now.saturating_sub(30 * day),
            Period::All => 0,
        };
        self.totals = Totals::default();
        self.models.clear();
        self.projects.clear();
        self.recent.clear();
        for (i, r) in rows.iter().enumerate() {
            if r.at < from
                || self.project.as_ref().is_some_and(|v| *v != r.project)
                || self.model.as_ref().is_some_and(|v| *v != r.model)
            {
                continue;
            }
            if self.recent.len() < 100 {
                self.recent.push(i);
            }
            self.totals.add(r);
            self.models.entry(r.model.clone()).or_default().add(r);
            self.projects.entry(r.project.clone()).or_default().add(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DAY: u64 = 86400;
    fn record(at: u64, model: &str, project: &str, cost: Option<u64>) -> UsageRecord {
        UsageRecord {
            at,
            model: model.into(),
            project: project.into(),
            provider: "local".into(),
            conversation: "1".into(),
            status: "ok".into(),
            input_tokens: Some(5),
            output_tokens: None,
            cached_tokens: None,
            latency_ms: 30,
            cost_micro_usd: cost,
        }
    }
    #[test]
    fn usage_filters_intersect_and_missing_prices_stay_unknown() {
        let now = 45 * DAY + 600;
        let rows = [
            record(now, "a", "one", None),
            record(now - 600, "b", "one", Some(12)),
            record(now - 601, "b", "two", Some(1)),
            record(now - 31 * DAY, "b", "one", Some(50)),
        ];
        let mut view = Usage::default();
        view.rebuild(&rows, now);
        assert_eq!(
            (view.totals.count, view.totals.cost, view.totals.unknown),
            (3, Some(13), 1)
        );
        assert_eq!(view.models["a"].cost, None);
        assert_eq!(view.projects["one"].input, Some(10));
        assert_eq!(view.totals.output, None);
        view.period = Period::Today;
        view.rebuild(&rows, now);
        assert_eq!(view.recent, [0, 1]);
        view.period = Period::All;
        view.model = Some("b".into());
        view.project = Some("one".into());
        view.rebuild(&rows, now);
        assert_eq!(view.recent, [1, 3]);
        view.period = Period::Week;
        view.rebuild(&rows, now);
        assert_eq!(view.recent, [1]);
    }
    #[test]
    fn monthly_spending_is_independent_of_filters_and_excludes_failures() {
        let mut failed = record(123, "b", "one", Some(100));
        failed.status = "error".into();
        let rows = [
            record(123, "a", "one", Some(10)),
            failed,
            record(50, "b", "two", Some(30)),
        ];
        let mut u = Usage::default();
        u.load(&rows, 100, Some(10));
        u.filter(Filter::Project(Some("two".into())), &rows);
        assert_eq!(u.month_spent, 10);
        assert_eq!(u.budget, Some(10));
        u.load(&[], 100, None);
        assert!(u.project.is_none());
        assert!(u.recent.is_empty());
    }
}
