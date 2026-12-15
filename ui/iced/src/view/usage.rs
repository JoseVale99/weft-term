use super::*;
use crate::usage::{Filter, Period, Totals};
use iced::widget::{column, progress_bar};

fn number(n: Option<u64>) -> String {
    n.map_or_else(|| "—".into(), |n| n.to_string())
}
fn money(n: Option<u64>) -> String {
    n.map_or_else(
        || "—".into(),
        |n| format!("${}.{:06}", n / 1_000_000, n % 1_000_000),
    )
}
fn summary<'a>(name: &str, t: &Totals, p: &Colors) -> El<'a> {
    row![
        label(name, p.fg, 13).width(Fill),
        label(t.count.to_string(), p.fg, 13).width(88),
        label(number(t.input), p.muted, 13).width(95),
        label(number(t.output), p.muted, 13).width(95),
        label(money(t.cost), p.accent, 13).width(115)
    ]
    .spacing(6)
    .into()
}
impl App {
    pub(super) fn usage_report(&self) -> El<'_> {
        let p = self.palette();
        let u = &self.chat.usage;
        let tr = |es: &'static str, en: &'static str| if self.prefs.english { en } else { es };
        let mut periods = row![].spacing(4);
        for (period, name) in [
            (Period::Today, tr("Hoy", "Today")),
            (Period::Week, tr("7 días", "7 days")),
            (Period::Month, tr("30 días", "30 days")),
            (Period::All, tr("Todo", "All")),
        ] {
            let active = u.period == period;
            periods = periods.push(
                button(label(name, if active { p.accent } else { p.muted }, 13))
                    .padding([8, 12])
                    .style(style(p.accent, active))
                    .on_press(UsageFilter(Filter::Period(period))),
            );
        }
        let mut filters = row![].spacing(8).align_y(Center);
        for (name, values, selected, make) in [
            (
                tr("Todos los modelos", "All models"),
                &u.model_choices,
                &u.model,
                Filter::Model as fn(Option<String>) -> Filter,
            ),
            (
                tr("Todos los proyectos", "All projects"),
                &u.project_choices,
                &u.project,
                Filter::Project,
            ),
        ] {
            filters = filters.push(
                pick_list(values.as_slice(), selected.as_ref(), move |v| {
                    UsageFilter(make(Some(v)))
                })
                .placeholder(name)
                .width(Fill)
                .text_size(13)
                .padding(9)
                .style(appearance::selector(p))
                .menu_style(appearance::choices(p)),
            );
            if selected.is_some() {
                filters = filters.push(control(icon!("x"), "", p.muted, UsageFilter(make(None))))
            }
        }
        let mut body = column![periods, filters].spacing(14);
        if let Some(error) = &self.chat.error {
            body = body.push(label(self.tr(error), p.accent, 13));
        }
        let mut budget = column![label(
            format!(
                "{}   {}",
                tr("Este mes · USD", "This month · USD"),
                money(Some(u.month_spent))
            ),
            p.accent,
            19
        )]
        .spacing(9);
        if let Some(limit) = u.budget.filter(|v| *v > 0) {
            let ratio = u.month_spent as f32 / limit as f32;
            let title = if u.month_spent >= limit {
                tr("Presupuesto alcanzado", "Budget reached")
            } else {
                tr("Presupuesto mensual", "Monthly budget")
            };
            budget = budget
                .push(label(
                    format!("{title}  {}  ·  {:.1} %", money(Some(limit)), ratio * 100.),
                    p.fg,
                    13,
                ))
                .push(progress_bar(0.0..=1., ratio.min(1.)).girth(6));
        }
        body = body
            .push(
                container(budget)
                    .width(Fill)
                    .padding(16)
                    .style(paint(p.panel)),
            )
            .push(label(
                tr(
                    "Estimación con tarifas conocidas · Hasta 5.000 registros",
                    "Estimate with known rates · Up to 5,000 records",
                ),
                p.muted,
                12,
            ));
        if u.totals.count == 0 {
            return body
                .push(label(
                    tr(
                        "Sin solicitudes en este periodo",
                        "No requests in this period",
                    ),
                    p.fg,
                    14,
                ))
                .into();
        }
        for (name, groups) in [
            (self.tr("Modelo"), &u.models),
            (tr("Proyecto", "Project"), &u.projects),
        ] {
            body = body.push(line(p.fg)).push(
                row![
                    label(name, p.accent, 14).width(Fill),
                    label(tr("Peticiones", "Requests"), p.muted, 12).width(88),
                    label(tr("Entrada", "Input"), p.muted, 12).width(95),
                    label(tr("Salida", "Output"), p.muted, 12).width(95),
                    label("USD", p.muted, 12).width(115)
                ]
                .spacing(6),
            );
            let mut entries = groups.iter().collect::<Vec<_>>();
            entries.sort_by_key(|(_, t)| std::cmp::Reverse(t.count));
            for (key, total) in entries {
                body = body.push(summary(
                    if key.is_empty() {
                        tr("Desconocido", "Unknown")
                    } else {
                        key
                    },
                    total,
                    p,
                ));
            }
        }
        body = body.push(line(p.fg)).push(summary("Total", &u.totals, p));
        if u.totals.unknown > 0 {
            body = body.push(label(
                format!(
                    "{} {}",
                    u.totals.unknown,
                    tr("sin tarifa conocida", "without known pricing")
                ),
                p.muted,
                12,
            ));
        }
        body = body.push(label(
            tr("Solicitudes recientes", "Recent requests"),
            p.accent,
            15,
        ));
        for i in &u.recent {
            let r = &self.chat.records[*i];
            body = body
                .push(line(p.fg))
                .push(label(
                    format!(
                        "{}   ·   {} / {}   ·   {}   ·   {}",
                        crate::chat::stamp(r.at),
                        r.provider,
                        r.model,
                        r.project,
                        r.status
                    ),
                    p.fg,
                    13,
                ))
                .push(label(
                    format!(
                        "↑ {}    ↓ {}    ·    {} {}    ·    {} ms    ·    {}",
                        number(r.input_tokens),
                        number(r.output_tokens),
                        tr("Caché", "Cached"),
                        number(r.cached_tokens),
                        r.latency_ms,
                        money(r.cost_micro_usd)
                    ),
                    p.muted,
                    12,
                ));
        }
        body.into()
    }
}
