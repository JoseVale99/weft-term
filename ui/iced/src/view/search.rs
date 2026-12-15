use super::*;
use iced::widget::column;
use weft_term::BlockState;
impl App {
    pub(super) fn search_panel(&self, panel: Panel) -> El<'_> {
        let p = self.palette();
        let global = panel == Panel::Search;
        let mut results = column![].spacing(8);
        let query = self.query.trim().to_lowercase();
        let mut hits = 0;
        if global && !query.is_empty() {
            let found = &self.search.results;
            if self.search.pending.is_some() || self.search.running {
                results = results.push(label(self.tr("Buscando archivos…"), p.muted, 12));
            }
            if !found.files.is_empty() {
                results = results.push(label(self.tr("Archivos"), p.accent, 13));
                let mut previous = None;
                for (root, path) in &found.files {
                    if previous != Some(root) {
                        results =
                            results.push(label(shorten(&root.to_string_lossy(), 45), p.muted, 11));
                        previous = Some(root);
                    }
                    let relative = path.strip_prefix(root).unwrap_or(path).to_string_lossy();
                    results = results.push(control(
                        icon!("folder-open"),
                        &shorten(&relative, 46),
                        p.fg,
                        SelectProject(root.clone(), path.clone()),
                    ));
                    hits += 1;
                }
            }
            if found.partial {
                results = results.push(label(self.tr("Resultados parciales"), p.muted, 11));
            }
        }
        let mut blocks = 0;
        if !global || !query.is_empty() {
            'tabs: for (i, t) in self.tabs.iter().enumerate() {
                if t.group.id != self.tab().group.id {
                    continue;
                }
                for (&id, screen) in t.panes.iter() {
                    if !global && (i != self.index || id != t.active) {
                        continue;
                    }
                    for b in screen
                        .term
                        .blocks
                        .iter()
                        .rev()
                        .filter(|b| b.state != BlockState::Prompt)
                        .take(100)
                    {
                        let output = crate::search::transcript(
                            &screen.shell,
                            b.state == BlockState::Done,
                            screen.term.block_output(b.id).unwrap_or_default(),
                        );
                        if !query.is_empty()
                            && ![&b.command, &b.cwd, output]
                                .iter()
                                .any(|s| s.to_lowercase().contains(&query))
                        {
                            continue;
                        }
                        if global && blocks == 0 {
                            results = results.push(label(self.tr("Bloques"), p.accent, 13));
                        }
                        let key = (t.id, id, b.id);
                        let expanded = self.search.expanded == Some(key);
                        let interrupted =
                            b.aborted || (b.state == BlockState::Running && screen.error.is_some());
                        let status = if interrupted {
                            self.tr("Interrumpido").to_owned()
                        } else if let Some(code) = b.exit_code {
                            format!("{} {code}", self.tr("Salida"))
                        } else if b.state == BlockState::Running {
                            self.tr("En ejecución").to_owned()
                        } else {
                            self.tr("Finalizado").to_owned()
                        };
                        let command = if b.command.is_empty() {
                            self.tr("Comando sin nombre")
                        } else {
                            &b.command
                        };
                        let mut card = column![
                            button(
                                column![
                                    label(
                                        if expanded {
                                            command.to_owned()
                                        } else {
                                            shorten(command, 65)
                                        },
                                        p.fg,
                                        13
                                    )
                                    .font(Font::MONOSPACE),
                                    label(
                                        format!(
                                            "{}  ·  {}  {}",
                                            t.name(),
                                            status,
                                            if expanded { "▴" } else { "▾" }
                                        ),
                                        if b.failed() || interrupted {
                                            p.ansi[1]
                                        } else {
                                            p.accent
                                        },
                                        11
                                    )
                                ]
                                .spacing(4)
                            )
                            .width(Fill)
                            .padding(9)
                            .style(style(p.accent, false))
                            .on_press(ExpandBlock(key))
                        ];
                        if expanded {
                            let mut details = column![label(&b.cwd, p.muted, 11)].spacing(8);
                            if !output.is_empty() {
                                details = details.push(
                                    container(scrollable(
                                        label(output.trim_end_matches('\n'), p.fg, 12)
                                            .font(Font::MONOSPACE),
                                    ))
                                    .max_height(220),
                                );
                            }
                            let mut actions = row![].spacing(3);
                            if !b.command.is_empty() {
                                actions = actions.push(control(
                                    icon!("clipboard"),
                                    self.tr("Copiar comando"),
                                    p.fg,
                                    CopyString(b.command.clone()),
                                ));
                            }
                            if !output.is_empty() {
                                actions = actions.push(control(
                                    icon!("clipboard"),
                                    self.tr("Copiar salida"),
                                    p.fg,
                                    CopyString(output.into()),
                                ));
                            }
                            actions = actions.push(control(
                                icon!("square-terminal"),
                                self.tr("Ir al panel"),
                                p.accent,
                                Jump(i, id, 0),
                            ));
                            card = card
                                .push(line(p.fg))
                                .push(container(details.push(actions.wrap())).padding(8));
                        }
                        results = results.push(container(card).width(Fill).style(move |_| {
                            container::background(p.base)
                                .border(iced::border::rounded(8).width(1).color(alpha(p.fg, 0.1)))
                        }));
                        blocks += 1;
                        if blocks == if global { 20 } else { 100 } {
                            break 'tabs;
                        }
                    }
                }
            }
        }
        hits += blocks;
        if global && !query.is_empty() {
            let mut lines = 0;
            'tabs: for (i, t) in self.tabs.iter().enumerate() {
                if t.group.id != self.tab().group.id {
                    continue;
                }
                for (&id, s) in t.panes.iter() {
                    for (offset, value) in s.matching_lines(&query).iter() {
                        if lines == 0 {
                            results = results.push(label(self.tr("Terminal"), p.accent, 13));
                        }
                        results = results.push(
                            button(label(format!("{}   ·   {}", t.name(), value), p.fg, 12))
                                .style(style(p.accent, false))
                                .on_press(Jump(i, id, *offset)),
                        );
                        lines += 1;
                        if lines == 60 {
                            break 'tabs;
                        }
                    }
                }
            }
            hits += lines;
        }
        if hits == 0 && !self.search.running && self.search.pending.is_none() {
            let hint = if query.is_empty() {
                if global {
                    "Busca archivos, comandos y salida en tus terminales."
                } else {
                    "Los bloques requieren integración del shell."
                }
            } else {
                "Sin coincidencias"
            };
            results = results.push(label(self.tr(hint), p.muted, 12));
        }
        column![
            self.tool_tabs(panel),
            row![
                text_input(
                    self.tr(if global {
                        "Buscar en el espacio"
                    } else {
                        "Filtrar bloques…"
                    }),
                    &self.query
                )
                .size(13)
                .padding(9)
                .id("entry")
                .on_input(Query)
                .style(field(p)),
                control(icon!("rotate-ccw"), "", p.muted, Query(self.query.clone()))
            ]
            .align_y(Center),
            scrollable(results).height(Fill)
        ]
        .spacing(10)
        .into()
    }
}
