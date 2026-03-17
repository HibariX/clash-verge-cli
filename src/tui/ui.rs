use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, Tabs, Wrap},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app_config::UiLanguage,
    display::truncate_display,
    profiles::{byte_label, display_name, file_name, format_epoch, format_path},
};

use super::app::{GroupsPane, ProfileFormField, ProfileModal, TuiApp};

pub fn draw(frame: &mut Frame, app: &mut TuiApp) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(2),
        ])
        .split(frame.area());

    draw_tabs(frame, layout[0], app.tabs(), app.current_tab());

    match app.current_tab() {
        0 => draw_home(frame, layout[1], app),
        1 => draw_groups(frame, layout[1], app),
        2 => draw_profiles(frame, layout[1], app),
        _ => draw_settings(frame, layout[1], app),
    }

    let footer = Paragraph::new(app.status_line())
        .style(Style::default().fg(Color::DarkGray))
        .wrap(Wrap { trim: true });
    frame.render_widget(footer, layout[2]);

    if let Some(modal) = app.profile_modal().cloned() {
        draw_profile_modal(frame, app.language(), modal);
    }
}

fn draw_tabs(frame: &mut Frame, area: Rect, tabs: Tabs<'static>, selected: usize) {
    let tabs = tabs
        .block(Block::default().borders(Borders::ALL).title("cvg"))
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .select(selected);
    frame.render_widget(tabs, area);
}

fn draw_home(frame: &mut Frame, area: Rect, app: &TuiApp) {
    let language = app.language();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Length(5),
            Constraint::Length(6),
            Constraint::Min(0),
        ])
        .split(area);

    let selected_profile = app
        .selected_profile_display_name()
        .unwrap_or_else(|| "-".to_string());
    let selected_group = app.selected_group_name().unwrap_or("-").to_string();
    let selected_node = app.selected_node_name().unwrap_or("-").to_string();
    let route = truncate_display(
        &format!("{selected_profile} -> {selected_group} -> {selected_node}"),
        60,
    );

    let controller = Paragraph::new(vec![
        Line::from(vec![Span::styled(
            app.connection_label(),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )]),
        home_kv_line(
            if language.is_chinese() {
                "来源"
            } else {
                "Source"
            },
            app.connection_source(),
            Style::default().fg(Color::White),
        ),
    ])
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(if language.is_chinese() {
                "连接"
            } else {
                "Connection"
            }),
    )
    .wrap(Wrap { trim: true });
    frame.render_widget(controller, chunks[0]);

    let runtime = if let Some(snapshot) = app.snapshot() {
        Paragraph::new(vec![
            Line::from(vec![
                Span::styled(
                    if language.is_chinese() {
                        "版本"
                    } else {
                        "Version"
                    },
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(": "),
                Span::styled(
                    snapshot.version.display_version(),
                    Style::default().fg(Color::White),
                ),
                Span::raw("   "),
                Span::styled(
                    if language.is_chinese() {
                        "模式"
                    } else {
                        "Mode"
                    },
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(": "),
                Span::styled(
                    snapshot.config.mode_label(),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("HTTP", Style::default().fg(Color::DarkGray)),
                Span::raw(": "),
                Span::styled(
                    port_label(snapshot.config.port),
                    Style::default().fg(Color::Cyan),
                ),
                Span::raw("   "),
                Span::styled("SOCKS", Style::default().fg(Color::DarkGray)),
                Span::raw(": "),
                Span::styled(
                    port_label(snapshot.config.socks_port),
                    Style::default().fg(Color::Cyan),
                ),
                Span::raw("   "),
                Span::styled("Mixed", Style::default().fg(Color::DarkGray)),
                Span::raw(": "),
                Span::styled(
                    port_label(snapshot.config.mixed_port),
                    Style::default().fg(Color::Cyan),
                ),
            ]),
            Line::from(vec![
                Span::styled(
                    if language.is_chinese() {
                        "HTTP 密钥"
                    } else {
                        "HTTP Secret"
                    },
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(": "),
                Span::styled(
                    if snapshot
                        .config
                        .secret
                        .as_deref()
                        .is_some_and(|value| !value.is_empty())
                    {
                        if language.is_chinese() {
                            "已设置"
                        } else {
                            "<set>"
                        }
                    } else if language.is_chinese() {
                        "未设置"
                    } else {
                        "<empty>"
                    },
                    Style::default().fg(Color::White),
                ),
                Span::raw("   "),
                Span::styled(
                    if language.is_chinese() {
                        "策略组"
                    } else {
                        "Proxy Groups"
                    },
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(": "),
                Span::styled(
                    snapshot.groups.len().to_string(),
                    Style::default().fg(Color::Yellow),
                ),
                Span::raw("   "),
                Span::styled(
                    if language.is_chinese() {
                        "订阅"
                    } else {
                        "Subscriptions"
                    },
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(": "),
                Span::styled(
                    app.profile_rows().len().to_string(),
                    Style::default().fg(Color::Yellow),
                ),
            ]),
        ])
    } else {
        Paragraph::new(if language.is_chinese() {
            "等待控制器返回数据..."
        } else {
            "waiting for controller response..."
        })
    }
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(if language.is_chinese() {
                "运行状态"
            } else {
                "Runtime"
            }),
    )
    .wrap(Wrap { trim: true });
    frame.render_widget(runtime, chunks[1]);

    let selection = Paragraph::new(vec![
        home_kv_line(
            if language.is_chinese() {
                "选中订阅"
            } else {
                "Selected Profile"
            },
            selected_profile,
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Line::from(vec![
            Span::styled(
                if language.is_chinese() {
                    "选中策略组"
                } else {
                    "Selected Group"
                },
                Style::default().fg(Color::DarkGray),
            ),
            Span::raw(": "),
            Span::styled(
                format!(" {selected_group} "),
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        home_kv_line(
            if language.is_chinese() {
                "选中节点"
            } else {
                "Selected Node"
            },
            selected_node,
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        home_kv_line(
            if language.is_chinese() {
                "生效路径"
            } else {
                "Active Route"
            },
            route,
            Style::default().fg(Color::White),
        ),
    ])
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(if language.is_chinese() {
                "当前选择"
            } else {
                "Current Route"
            }),
    )
    .wrap(Wrap { trim: true });
    frame.render_widget(selection, chunks[2]);

    let help = Paragraph::new(vec![
        Line::from(vec![
            Span::styled("m", Style::default().fg(Color::Yellow)),
            Span::raw(if language.is_chinese() {
                " 切换模式   "
            } else {
                " cycle mode   "
            }),
            Span::styled("r", Style::default().fg(Color::Yellow)),
            Span::raw(if language.is_chinese() {
                " 立即刷新"
            } else {
                " refresh"
            }),
        ]),
        Line::from(vec![
            Span::styled("Tab / h / l", Style::default().fg(Color::Yellow)),
            Span::raw(if language.is_chinese() {
                " 切换页面   "
            } else {
                " switch page   "
            }),
            Span::styled("q", Style::default().fg(Color::Yellow)),
            Span::raw(if language.is_chinese() {
                " 退出"
            } else {
                " quit"
            }),
        ]),
    ])
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(if language.is_chinese() {
                "操作"
            } else {
                "Actions"
            }),
    );
    frame.render_widget(help, chunks[3]);
}

fn draw_groups(frame: &mut Frame, area: Rect, app: &mut TuiApp) {
    let language = app.language();
    if app.groups().is_empty() {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(if language.is_chinese() {
                "策略组"
            } else {
                "Proxy Groups"
            });
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(Clear, inner);
        frame.render_widget(
            Paragraph::new(if language.is_chinese() {
                "没有可用的策略组"
            } else {
                "no proxy groups"
            }),
            inner,
        );
        return;
    }

    let groups = app.groups().to_vec();
    let selected_group = app.selected_group().cloned();
    let groups_pane = app.groups_pane();
    let active_group_name = app.selected_group_name();

    let panes = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(area);

    let group_rows = groups
        .iter()
        .map(|group| {
            let is_active_group = Some(group.name.as_str()) == active_group_name;
            let name = if is_active_group {
                format!("* {}", truncate_display(&group.name, 22))
            } else {
                truncate_display(&group.name, 24)
            };
            let name_style = if is_active_group {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let current_style = if is_active_group {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            Row::new(vec![
                Cell::from(name).style(name_style),
                Cell::from(truncate_display(&group.kind, 12))
                    .style(Style::default().fg(Color::Yellow)),
                Cell::from(truncate_display(
                    group.current.as_deref().unwrap_or("-"),
                    28,
                ))
                .style(current_style),
                Cell::from(group.member_count().to_string())
                    .style(Style::default().fg(Color::Cyan)),
            ])
        })
        .collect::<Vec<_>>();

    let table = Table::new(
        group_rows,
        [
            Constraint::Fill(3),
            Constraint::Length(12),
            Constraint::Fill(4),
            Constraint::Length(5),
        ],
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(if language.is_chinese() {
                "策略组"
            } else {
                "Proxy Groups"
            })
            .border_style(focused_border(groups_pane == GroupsPane::Groups)),
    )
    .header(
        Row::new(vec![
            if language.is_chinese() {
                "名称"
            } else {
                "Name"
            },
            if language.is_chinese() {
                "类型"
            } else {
                "Type"
            },
            if language.is_chinese() {
                "当前"
            } else {
                "Current"
            },
            "Cnt",
        ])
        .style(Style::default().fg(Color::DarkGray))
        .bottom_margin(1),
    )
    .column_spacing(1)
    .highlight_style(
        Style::default()
            .bg(Color::Blue)
            .fg(Color::Black)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol(">> ");

    frame.render_stateful_widget(table, panes[0], app.groups_state());

    draw_nodes(frame, panes[1], app, selected_group, groups_pane);
}

fn draw_profiles(frame: &mut Frame, area: Rect, app: &mut TuiApp) {
    let language = app.language();
    let panes = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(36), Constraint::Percentage(64)])
        .split(area);

    let rows = app
        .profile_rows()
        .iter()
        .map(|profile| {
            let current = if profile.is_current { "*" } else { "" };
            let name_style = if profile.is_current {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            Row::new(vec![
                Cell::from(current).style(Style::default().fg(Color::Cyan)),
                Cell::from(truncate_display(&profile.name, 22)).style(name_style),
                Cell::from(profile.kind.clone()).style(Style::default().fg(Color::Yellow)),
                Cell::from(format_epoch(profile.updated)),
            ])
        })
        .collect::<Vec<_>>();

    let table = Table::new(
        rows,
        [
            Constraint::Length(3),
            Constraint::Fill(3),
            Constraint::Length(8),
            Constraint::Length(19),
        ],
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(if language.is_chinese() {
                "订阅列表"
            } else {
                "Subscriptions"
            }),
    )
    .header(
        Row::new(vec![
            if language.is_chinese() {
                "当前"
            } else {
                "Cur"
            },
            if language.is_chinese() {
                "名称"
            } else {
                "Name"
            },
            if language.is_chinese() {
                "类型"
            } else {
                "Type"
            },
            if language.is_chinese() {
                "更新时间"
            } else {
                "Updated"
            },
        ])
        .style(Style::default().fg(Color::DarkGray))
        .bottom_margin(1),
    )
    .column_spacing(1)
    .highlight_symbol(">> ")
    .highlight_style(
        Style::default()
            .bg(Color::Blue)
            .fg(Color::Black)
            .add_modifier(Modifier::BOLD),
    );
    frame.render_stateful_widget(table, panes[0], app.profiles_state());

    let detail_block = Block::default()
        .borders(Borders::ALL)
        .title(if language.is_chinese() {
            "订阅详情"
        } else {
            "Subscription Details"
        });
    let detail_inner = detail_block.inner(panes[1]);
    frame.render_widget(detail_block, panes[1]);

    if let Some(profile) = app.selected_profile().cloned() {
        let mut lines = vec![
            Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "名称"
                } else {
                    "Name"
                },
                display_name(&profile)
            )),
            Line::from(format!(
                "{}: {}",
                if language.is_chinese() { "UID" } else { "UID" },
                profile.uid
            )),
            Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "类型"
                } else {
                    "Type"
                },
                profile.kind
            )),
            Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "当前"
                } else {
                    "Current"
                },
                if app
                    .profile_rows()
                    .iter()
                    .any(|item| item.uid == profile.uid && item.is_current)
                {
                    language.yes()
                } else {
                    language.no()
                }
            )),
            Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "文件"
                } else {
                    "File"
                },
                file_name(&profile)
            )),
        ];

        if let Some(path) = app.selected_profile_path() {
            lines.push(Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "路径"
                } else {
                    "Path"
                },
                format_path(&path)
            )));
        }
        if let Some(url) = profile.url.as_deref() {
            lines.push(Line::from(format!(
                "{}: {url}",
                if language.is_chinese() {
                    "链接"
                } else {
                    "URL"
                }
            )));
        }
        if let Some(home) = profile.home.as_deref() {
            lines.push(Line::from(format!(
                "{}: {home}",
                if language.is_chinese() {
                    "主页"
                } else {
                    "Home"
                }
            )));
        }
        lines.push(Line::from(format!(
            "{}: {}",
            if language.is_chinese() {
                "更新时间"
            } else {
                "Updated"
            },
            format_epoch(profile.updated)
        )));

        if let Some(option) = profile.option.as_ref() {
            lines.push(Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "更新间隔"
                } else {
                    "Update Interval"
                },
                option
                    .update_interval
                    .map(|value| {
                        if language.is_chinese() {
                            format!("{value} 分钟")
                        } else {
                            format!("{value} min")
                        }
                    })
                    .unwrap_or_else(|| "-".to_string())
            )));
            lines.push(Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "自动更新"
                } else {
                    "Auto Update"
                },
                option
                    .allow_auto_update
                    .map(|value| { if value { language.yes() } else { language.no() } })
                    .unwrap_or("-")
            )));
            lines.push(Line::from(format!(
                "{}: merge={} script={} rules={} proxies={} groups={}",
                if language.is_chinese() {
                    "辅助文件"
                } else {
                    "Helpers"
                },
                option.merge.as_deref().unwrap_or("-"),
                option.script.as_deref().unwrap_or("-"),
                option.rules.as_deref().unwrap_or("-"),
                option.proxies.as_deref().unwrap_or("-"),
                option.groups.as_deref().unwrap_or("-"),
            )));
        }

        if let Some(extra) = profile.extra.as_ref() {
            lines.push(Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "已用上传"
                } else {
                    "Usage Upload"
                },
                byte_label(extra.upload)
            )));
            lines.push(Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "已用下载"
                } else {
                    "Usage Download"
                },
                byte_label(extra.download)
            )));
            lines.push(Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "总流量"
                } else {
                    "Usage Total"
                },
                byte_label(extra.total)
            )));
            lines.push(Line::from(format!(
                "{}: {}",
                if language.is_chinese() {
                    "到期时间"
                } else {
                    "Expire"
                },
                format_epoch(extra.expire)
            )));
        }

        if !profile.selected.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                if language.is_chinese() {
                    "节点选择"
                } else {
                    "Selections"
                },
                Style::default().add_modifier(Modifier::BOLD),
            )));
            for selected in &profile.selected {
                lines.push(Line::from(format!("{} -> {}", selected.name, selected.now)));
            }
        }

        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            if language.is_chinese() {
                "操作"
            } else {
                "Actions"
            },
            Style::default().add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(if language.is_chinese() {
            "a 新增   e 编辑   u 更新   U 全量更新   d 删除"
        } else {
            "a add   e edit   u update   U update all   d delete"
        }));

        let paragraph = Paragraph::new(lines).wrap(Wrap { trim: true });
        frame.render_widget(paragraph, detail_inner);
    } else {
        let empty = app.profiles_error().unwrap_or(if language.is_chinese() {
            "没有订阅"
        } else {
            "no subscriptions found"
        });
        frame.render_widget(
            Paragraph::new(empty).wrap(Wrap { trim: true }),
            detail_inner,
        );
    }
}

fn draw_settings(frame: &mut Frame, area: Rect, app: &mut TuiApp) {
    let language = app.language();
    let panes = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(8), Constraint::Min(0)])
        .split(area);

    let options = app.language_options();
    let rows = options
        .iter()
        .map(|option| {
            Row::new(vec![
                Cell::from(if *option == app.language() { "*" } else { "" })
                    .style(Style::default().fg(Color::Cyan)),
                Cell::from(option.display_name()).style(if *option == app.language() {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                }),
                Cell::from(option.code()).style(Style::default().fg(Color::Yellow)),
            ])
        })
        .collect::<Vec<_>>();

    let table = Table::new(
        rows,
        [
            Constraint::Length(3),
            Constraint::Fill(1),
            Constraint::Length(10),
        ],
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(if language.is_chinese() {
                "语言设置"
            } else {
                "Language"
            }),
    )
    .header(
        Row::new(vec![
            if language.is_chinese() {
                "当前"
            } else {
                "Cur"
            },
            if language.is_chinese() {
                "语言"
            } else {
                "Language"
            },
            if language.is_chinese() {
                "代码"
            } else {
                "Code"
            },
        ])
        .style(Style::default().fg(Color::DarkGray))
        .bottom_margin(1),
    )
    .column_spacing(1)
    .highlight_symbol(">> ")
    .highlight_style(
        Style::default()
            .bg(Color::Blue)
            .fg(Color::Black)
            .add_modifier(Modifier::BOLD),
    );
    frame.render_stateful_widget(table, panes[0], app.settings_state());

    let detail = Block::default()
        .borders(Borders::ALL)
        .title(if language.is_chinese() {
            "说明"
        } else {
            "Details"
        });
    let inner = detail.inner(panes[1]);
    frame.render_widget(detail, panes[1]);

    let selected = app.selected_language_option();
    let config_path = app
        .app_config_path()
        .map(|path| format_path(&path))
        .unwrap_or_else(|| {
            if language.is_chinese() {
                "无法解析配置路径".to_string()
            } else {
                "config path unavailable".to_string()
            }
        });

    let lines = vec![
        Line::from(format!(
            "{}: {}",
            if language.is_chinese() {
                "当前语言"
            } else {
                "Current Language"
            },
            app.language().display_name()
        )),
        Line::from(format!(
            "{}: {}",
            if language.is_chinese() {
                "选中语言"
            } else {
                "Selected Language"
            },
            selected.display_name()
        )),
        Line::from(format!(
            "{}: {}",
            if language.is_chinese() {
                "配置文件"
            } else {
                "Config File"
            },
            config_path
        )),
        Line::from(""),
        Line::from(if language.is_chinese() {
            "按 Enter 保存语言设置，保存后立即生效。"
        } else {
            "Press Enter to save the selected language. Changes apply immediately."
        }),
        Line::from(if language.is_chinese() {
            "默认语言为简体中文。"
        } else {
            "The default language is Simplified Chinese."
        }),
    ];
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}

fn draw_nodes(
    frame: &mut Frame,
    area: Rect,
    app: &mut TuiApp,
    selected_group: Option<crate::controller::ProxyGroup>,
    groups_pane: GroupsPane,
) {
    let language = app.language();
    let Some(group) = selected_group else {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(if language.is_chinese() {
                "节点"
            } else {
                "Nodes"
            });
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(Clear, inner);
        frame.render_widget(
            Paragraph::new(if language.is_chinese() {
                "未选择策略组"
            } else {
                "no group selected"
            }),
            inner,
        );
        return;
    };

    let title = if let Some(delay_badge) = app.delay_test_badge_for_group(&group.name) {
        format!(
            "{} [{}: {} | {}]",
            if language.is_chinese() {
                "节点"
            } else {
                "Nodes"
            },
            if language.is_chinese() {
                "排序"
            } else {
                "sort"
            },
            app.node_sort_mode().label(language),
            delay_badge
        )
    } else {
        format!(
            "{} [{}: {}]",
            if language.is_chinese() {
                "节点"
            } else {
                "Nodes"
            },
            if language.is_chinese() {
                "排序"
            } else {
                "sort"
            },
            app.node_sort_mode().label(language)
        )
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(focused_border(groups_pane == GroupsPane::Nodes));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(5), Constraint::Min(0)])
        .split(inner);

    let info = Paragraph::new(vec![
        Line::from(format!(
            "{}: {}",
            if language.is_chinese() {
                "策略组"
            } else {
                "Group"
            },
            group.name
        )),
        Line::from(format!(
            "{}: {}",
            if language.is_chinese() {
                "当前"
            } else {
                "Current"
            },
            group.current.as_deref().unwrap_or("-")
        )),
        Line::from(format!(
            "{}: {}",
            if language.is_chinese() {
                "节点数"
            } else {
                "Nodes"
            },
            group.member_count()
        )),
        Line::from(format!(
            "{}: {}",
            if language.is_chinese() {
                "排序"
            } else {
                "Sort"
            },
            app.node_sort_mode().label(language)
        )),
        Line::from(
            app.delay_test_badge_for_group(&group.name)
                .map(|value| {
                    if language.is_chinese() {
                        format!("测速: {value}")
                    } else {
                        format!("Delay Test: {value}")
                    }
                })
                .unwrap_or_else(|| {
                    if language.is_chinese() {
                        "测速: 空闲".to_string()
                    } else {
                        "Delay Test: idle".to_string()
                    }
                }),
        ),
    ])
    .wrap(Wrap { trim: true });
    frame.render_widget(info, sections[0]);

    if app.node_rows().is_empty() {
        frame.render_widget(
            Paragraph::new(if language.is_chinese() {
                "没有节点"
            } else {
                "no nodes"
            }),
            sections[1],
        );
        return;
    }

    let rows = app
        .node_rows()
        .iter()
        .map(|node| {
            let name = if node.is_current {
                format!("* {}", truncate_display(&node.name, 32))
            } else {
                format!("  {}", truncate_display(&node.name, 32))
            };

            let name_style = if node.is_current {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else if node.alive {
                Style::default().fg(Color::White)
            } else {
                Style::default().fg(Color::DarkGray)
            };

            let delay = node
                .delay
                .map(|value| format!("{value}ms"))
                .unwrap_or_else(|| "-".to_string());
            let delay = if app.is_testing_group_delay(&group.name)
                || app.is_testing_node_delay(&group.name, &node.name)
            {
                format!(
                    "{} {}",
                    app.delay_spinner_frame().unwrap_or("-"),
                    truncate_display(&delay, 7)
                )
            } else {
                delay
            };

            Row::new(vec![
                Cell::from(name).style(name_style),
                Cell::from(delay),
                Cell::from(node.cnt.to_string()).style(Style::default().fg(Color::Yellow)),
            ])
        })
        .collect::<Vec<_>>();

    let table = Table::new(
        rows,
        [
            Constraint::Fill(1),
            Constraint::Length(10),
            Constraint::Length(5),
        ],
    )
    .header(
        Row::new(vec![
            if language.is_chinese() {
                "名称"
            } else {
                "Name"
            },
            if language.is_chinese() {
                "延迟"
            } else {
                "Delay"
            },
            "Cnt",
        ])
        .style(Style::default().fg(Color::DarkGray))
        .bottom_margin(1),
    )
    .column_spacing(1)
    .highlight_symbol(">> ")
    .highlight_style(
        Style::default()
            .bg(Color::Blue)
            .fg(Color::Black)
            .add_modifier(Modifier::BOLD),
    );
    frame.render_stateful_widget(table, sections[1], app.members_state());
}

fn draw_profile_modal(frame: &mut Frame, language: UiLanguage, modal: ProfileModal) {
    match modal {
        ProfileModal::Form(form) => {
            let is_add = form.mode == super::app::ProfileFormMode::Add;
            let area = centered_rect(frame.area(), 78, if is_add { 9 } else { 12 });
            frame.render_widget(Clear, area);

            let block = Block::default()
                .borders(Borders::ALL)
                .title(form.mode.title(language));
            let inner = block.inner(area);
            frame.render_widget(block, area);

            let sections = Layout::default()
                .direction(Direction::Vertical)
                .constraints(if is_add {
                    [
                        Constraint::Length(1),
                        Constraint::Length(3),
                        Constraint::Length(1),
                        Constraint::Length(0),
                    ]
                } else {
                    [
                        Constraint::Length(1),
                        Constraint::Length(3),
                        Constraint::Length(3),
                        Constraint::Length(1),
                    ]
                })
                .split(inner);

            frame.render_widget(
                Paragraph::new(if is_add {
                    if language.is_chinese() {
                        "输入订阅链接后按 Enter 创建。"
                    } else {
                        "Paste the subscription URL and press Enter to create."
                    }
                } else if language.is_chinese() {
                    "创建或编辑一个远程订阅。"
                } else {
                    "Create or edit a remote subscription."
                })
                .wrap(Wrap { trim: true }),
                sections[0],
            );

            if !is_add {
                draw_input_field(
                    frame,
                    language,
                    sections[1],
                    ProfileFormField::Name,
                    &form.name,
                    form.field,
                );
            }
            draw_input_field(
                frame,
                language,
                if is_add { sections[1] } else { sections[2] },
                ProfileFormField::Url,
                &form.url,
                form.field,
            );
            frame.render_widget(
                Paragraph::new(if is_add {
                    if language.is_chinese() {
                        format!("Enter {}  Esc 取消", form.mode.submit_label(language))
                    } else {
                        format!("Enter {}  Esc cancel", form.mode.submit_label(language))
                    }
                } else if language.is_chinese() {
                    format!(
                        "Tab 切换字段  Enter {}  Esc 取消",
                        form.mode.submit_label(language)
                    )
                } else {
                    format!(
                        "Tab switch field  Enter {}  Esc cancel",
                        form.mode.submit_label(language)
                    )
                }),
                if is_add { sections[2] } else { sections[3] },
            );

            let active_area = if is_add {
                sections[1]
            } else if form.field == ProfileFormField::Name {
                sections[1]
            } else {
                sections[2]
            };
            let active_value = if is_add {
                form.url.as_str()
            } else if form.field == ProfileFormField::Name {
                form.name.as_str()
            } else {
                form.url.as_str()
            };
            let cursor_x = active_area.x.saturating_add(
                1 + UnicodeWidthStr::width(active_value)
                    .min(active_area.width.saturating_sub(3) as usize) as u16,
            );
            let cursor_y = active_area.y.saturating_add(1);
            frame.set_cursor_position((cursor_x, cursor_y));
        }
        ProfileModal::ConfirmDelete { name, .. } => {
            let area = centered_rect(frame.area(), 60, 7);
            frame.render_widget(Clear, area);

            let block = Block::default()
                .borders(Borders::ALL)
                .title(if language.is_chinese() {
                    "删除订阅"
                } else {
                    "Delete Subscription"
                });
            let inner = block.inner(area);
            frame.render_widget(block, area);
            frame.render_widget(
                Paragraph::new(vec![
                    Line::from(if language.is_chinese() {
                        format!("确认删除订阅: {name}")
                    } else {
                        format!("Delete subscription: {name}")
                    }),
                    Line::from(if language.is_chinese() {
                        "这会移除该订阅文件及其关联的辅助模板。"
                    } else {
                        "This removes the profile file and its helper templates."
                    }),
                    Line::from(if language.is_chinese() {
                        "y 确认   n/Esc 取消"
                    } else {
                        "y confirm   n/Esc cancel"
                    }),
                ])
                .wrap(Wrap { trim: true }),
                inner,
            );
        }
    }
}

fn draw_input_field(
    frame: &mut Frame,
    language: UiLanguage,
    area: Rect,
    field: ProfileFormField,
    value: &str,
    active: ProfileFormField,
) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(field.label(language))
        .border_style(focused_border(field == active));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(value).wrap(Wrap { trim: false }), inner);
}

fn home_kv_line(
    label: &'static str,
    value: impl Into<String>,
    value_style: Style,
) -> Line<'static> {
    Line::from(vec![
        Span::styled(label, Style::default().fg(Color::DarkGray)),
        Span::raw(": "),
        Span::styled(value.into(), value_style),
    ])
}

fn port_label(port: Option<u16>) -> String {
    port.map(|value| value.to_string())
        .unwrap_or_else(|| "-".to_string())
}

fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(width.min(area.width.saturating_sub(2))),
            Constraint::Fill(1),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(height.min(area.height.saturating_sub(2))),
            Constraint::Fill(1),
        ])
        .split(horizontal[1])[1]
}

fn focused_border(focused: bool) -> Style {
    if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default()
    }
}
