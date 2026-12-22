use super::*;

#[derive(Clone, Copy, PartialEq)]
enum ExportMode {
    Chosen,
    Quick,
    MissingDialog,
}

struct ExportJob {
    stored: Stored,
    schema: arrow_schema::SchemaRef,
    sorted: Option<(usize, bool)>,
    rows: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportNote {
    pub text: SharedString,
    pub file: Option<PathBuf>,
}

impl QueryTab {
    pub fn save_as(&mut self, format: Export, cx: &mut Context<Self>) {
        let Some(job) = self.export_job(cx) else {
            return;
        };
        let dir = self.export_dir.clone();
        let name = self.export_name(format);
        let chosen = cx.prompt_for_new_path(dir.as_deref().unwrap_or(Path::new(".")), Some(&name));
        self.export_task = cx.spawn(async move |this, cx| {
            let (path, mode) = match chosen.await {
                Ok(Ok(Some(path))) => (path, ExportMode::Chosen),
                Ok(Ok(None)) => return,
                Ok(Err(_)) | Err(_) => {
                    let Some(dir) = dir else {
                        _ = this.update(cx, |this, cx| {
                            this.export_note = Some(Err(Problem::new(
                                "Couldn’t open the save dialog or locate Downloads. Check your desktop file picker and try again.",
                                "Save as…",
                                Command::SaveAs(format),
                            )));
                            cx.notify();
                        });
                        return;
                    };
                    (dir.join(name), ExportMode::MissingDialog)
                }

            };
            _ = this.update(cx, |this, cx| {
                this.write_export(job, path, format, mode, cx)
            });
        });
    }

    fn export_name(&self, format: Export) -> String {
        format!(
            "{}.{}",
            self.title.to_lowercase().replace(
                |c: char| c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\'),
                "-"
            ),
            format.extension()
        )
    }

    fn export_job(&mut self, cx: &mut Context<Self>) -> Option<ExportJob> {
        let grid = self.table.read(cx).delegate();
        let (Some(result), Some(stored)) = (&grid.result, grid.stored()) else {
            return None;
        };
        let job = match stored {
            Ok(stored) => ExportJob {
                stored: stored.clone(),
                schema: result.schema.clone(),
                sorted: grid.sorted,
                rows: result.rows(),
            },
            Err(why) => {
                self.export_note = Some(Err(Problem::new(
                    format!("Couldn’t export these rows. {why}"),
                    "Edit query",
                    Command::FocusEditor,
                )));
                cx.notify();
                return None;
            }
        };
        Some(job)
    }

    pub fn export_to(&mut self, path: std::path::PathBuf, format: Export, cx: &mut Context<Self>) {
        if let Some(job) = self.export_job(cx) {
            self.write_export(job, path, format, ExportMode::Chosen, cx);
        }
    }

    pub(crate) fn quick_export(&mut self, format: Export, cx: &mut Context<Self>) {
        let Some(dir) = self.export_dir.as_ref() else {
            return self.save_as(format, cx);
        };
        let path = dir.join(self.export_name(format));
        if let Some(job) = self.export_job(cx) {
            self.write_export(job, path, format, ExportMode::Quick, cx);
        }
    }

    fn write_export(
        &mut self,
        job: ExportJob,
        path: std::path::PathBuf,
        format: Export,
        mode: ExportMode,
        cx: &mut Context<Self>,
    ) {
        let ExportJob {
            stored,
            schema,
            sorted,
            rows,
        } = job;
        self.export_note = Some(Ok(ExportNote {
            text: "Exporting…".into(),
            file: None,
        }));
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let folder = path.parent().map(crate::plain_errors::short_path);
        let task = cx.background_spawn(async move {
            let dir = path.parent().unwrap_or(Path::new("."));
            if mode != ExportMode::Chosen {
                std::fs::create_dir_all(dir)?;
            }
            let temp = crate::workbench::file_mode::temp_in(dir)?;
            stored.export(&schema, sorted, temp.path(), format)?;
            if mode != ExportMode::Chosen {
                persist_new(temp, &path)
            } else {
                crate::workbench::file_mode::keep_mode(&temp, &path)?;
                temp.persist(&path)?;
                Ok(path)
            }
        });
        self.export_task = cx.spawn(async move |this, cx| {
            let result = task.await;
            _ = this.update(cx, |this, cx| {
                this.export_note = Some(match result {
                    Ok(path) => {
                        if let Some(dir) = path.parent() {
                            this.export_dir = Some(dir.to_owned());
                        }
                        let prefix = if mode == ExportMode::MissingDialog {
                            "Save dialog unavailable. "
                        } else {
                            ""
                        };
                        let rows = count_rows(rows);
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        Ok(ExportNote {
                            text: format!("{prefix}Saved {rows} to {name}").into(),
                            file: Some(path),
                        })
                    }
                    Err(e) => {
                        let cause = crate::plain_errors::file_cause(e.as_ref());
                        let message = match (name, folder) {
                            (Some(name), Some(folder)) => format!(
                                "Couldn’t save {name} in {folder}. {cause} Choose a writable folder and try again."
                            ),
                            _ => format!("Couldn’t save the file. {cause} Choose a writable folder and try again."),
                        };
                        Err(Problem::new(message, "Save as…", Command::SaveAs(format)))
                    }
                });
                cx.notify();
            });
        });
        cx.notify();
    }

    pub(super) fn render_result_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.table.read(cx).delegate().result.as_ref()?;
        let theme = tokens(cx);
        let note = self
            .export_note
            .as_ref()
            .and_then(|note| note.as_ref().ok())
            .map(|note| {
                let file = note.file.clone();
                div()
                    .id("export-note")
                    .test_support()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(theme.text_muted())
                    .child(note.text.clone())
                    .when_some(file, |el, file| {
                        let where_ = crate::plain_errors::short_path(&file);
                        let hint = if cfg!(target_os = "macos") {
                            format!("Show {where_} in Finder")
                        } else {
                            format!("Show {where_} in its folder")
                        };
                        el.cursor_pointer()
                            .hover(|el| el.text_color(theme.text()))
                            .tooltip(crate::app::layout::full_text(SharedString::from(hint)))
                            .on_click(move |_, _, cx| cx.reveal_path(&file))
                    })
            });
        const VIEWS: [ResultView; 2] = [ResultView::Rows, ResultView::Summary];
        let export = |format, id: &'static str, name: &str| {
            let hint = match &self.export_dir {
                Some(dir) => format!("Save a new {name} file in {}", dir.display()),
                None => format!("Choose where to save the {name} file"),
            };
            let command = Command::ExportRows(format);
            let hint = command.hint_for(&hint);
            command.button(id).quiet_button().tooltip(hint)
        };
        Some(
            h_flex()
                .px_3()
                .py_1p5()
                .gap_3()
                .bg(theme.panel())
                .border_b_1()
                .border_color(theme.border())
                .child(
                    TabBar::new("result-view")
                        .view_tabs(cx)
                        .selected_index(
                            VIEWS
                                .iter()
                                .position(|view| *view == self.view)
                                .unwrap_or(0),
                        )
                        .on_click(|ix, window, cx| {
                            window.dispatch_action(Box::new(Command::View(VIEWS[*ix])), cx);
                        })
                        .children(
                            VIEWS.map(|view| Tab::new().label(Command::View(view).control_label())),
                        ),
                )
                .child(div().flex_1())
                .children(note)
                .child(export(Export::Csv, "export-csv", "CSV"))
                .child(export(Export::Parquet, "export-parquet", "Parquet"))
                .child(
                    Button::new("export-options")
                        .quiet_button()
                        .icon(IconName::Ellipsis)
                        .accessibility_label("Export options")
                        .tooltip("Choose where to save")
                        .dropdown_menu(|menu, _, _| {
                            [Export::Csv, Export::Parquet]
                                .into_iter()
                                .fold(menu, |menu, format| {
                                    let command = Command::SaveAs(format);
                                    menu.menu(command.control_label(), Box::new(command))
                                })
                        }),
                )
                .into_any_element(),
        )
    }
}

fn persist_new(mut file: tempfile::NamedTempFile, path: &Path) -> anyhow::Result<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    let mut candidate = path.to_owned();
    for n in 2.. {
        match file.persist_noclobber(&candidate) {
            Ok(_) => return Ok(candidate),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                file = e.file;
                candidate = path.with_file_name(format!("{stem}-{n}{extension}"));
            }
            Err(e) => return Err(e.error.into()),
        }
    }
    unreachable!()
}
