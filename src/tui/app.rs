use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::{
    Terminal,
    backend::Backend,
    widgets::{TableState, Tabs},
};
use tokio::task::JoinHandle;

use crate::{
    app_config::{AppConfig, UiLanguage},
    controller::{ConnectionsResponse, ControllerClient, ProxyDetail, ProxyGroup, RuntimeSnapshot},
    profiles::{ProfileItem, ProfilesRepository, display_name, is_current},
    timefmt,
};

use super::ui;

const DELAY_TEST_URL: &str = "https://www.gstatic.com/generate_204";
const DELAY_TEST_TIMEOUT_MS: u64 = 5_000;
const DELAY_SPINNER_FRAMES: [&str; 4] = ["-", "\\", "|", "/"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupsPane {
    Groups,
    Nodes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeSortMode {
    Current,
    Count,
    Delay,
    Name,
}

impl NodeSortMode {
    pub const fn label(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Current => language.sort_current(),
            Self::Count => language.sort_count(),
            Self::Delay => language.sort_delay(),
            Self::Name => language.sort_name(),
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Current => Self::Count,
            Self::Count => Self::Delay,
            Self::Delay => Self::Name,
            Self::Name => Self::Current,
        }
    }
}

#[derive(Debug, Clone)]
pub struct NodeRow {
    pub name: String,
    pub alive: bool,
    pub delay: Option<u16>,
    pub cnt: usize,
    pub is_current: bool,
}

#[derive(Debug, Clone)]
pub struct ProfileRow {
    pub uid: String,
    pub name: String,
    pub kind: String,
    pub updated: Option<i64>,
    pub is_current: bool,
}

#[derive(Debug)]
struct DelayTestTask {
    kind: DelayTestKind,
    started_at: Instant,
    handle: JoinHandle<Result<DelayTestResult>>,
}

#[derive(Debug, Clone)]
enum DelayTestKind {
    Node {
        group_name: String,
        node_name: String,
    },
    Group {
        group_name: String,
        preferred_name: Option<String>,
    },
}

#[derive(Debug)]
enum DelayTestResult {
    Node {
        group_name: String,
        node_name: String,
        delay: u16,
    },
    Group {
        group_name: String,
        delays: HashMap<String, u16>,
        preferred_name: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub enum ProfileModal {
    Form(ProfileFormState),
    ConfirmDelete { uid: String, name: String },
}

#[derive(Debug, Clone)]
pub struct ProfileFormState {
    pub mode: ProfileFormMode,
    pub uid: Option<String>,
    pub name: String,
    pub url: String,
    pub field: ProfileFormField,
}

impl ProfileFormState {
    pub fn next_field(&mut self) {
        if self.mode == ProfileFormMode::Add {
            self.field = ProfileFormField::Url;
            return;
        }
        self.field = self.field.next();
    }

    pub fn previous_field(&mut self) {
        if self.mode == ProfileFormMode::Add {
            self.field = ProfileFormField::Url;
            return;
        }
        self.field = self.field.previous();
    }

    pub fn active_value_mut(&mut self) -> &mut String {
        if self.mode == ProfileFormMode::Add {
            return &mut self.url;
        }
        match self.field {
            ProfileFormField::Name => &mut self.name,
            ProfileFormField::Url => &mut self.url,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileFormMode {
    Add,
    Edit,
}

impl ProfileFormMode {
    pub const fn title(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Add => {
                if language.is_chinese() {
                    "新增订阅"
                } else {
                    "Add Subscription"
                }
            }
            Self::Edit => {
                if language.is_chinese() {
                    "编辑订阅"
                } else {
                    "Edit Subscription"
                }
            }
        }
    }

    pub const fn submit_label(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Add => {
                if language.is_chinese() {
                    "创建"
                } else {
                    "create"
                }
            }
            Self::Edit => {
                if language.is_chinese() {
                    "保存"
                } else {
                    "save"
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileFormField {
    Name,
    Url,
}

impl ProfileFormField {
    pub const fn label(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Name => {
                if language.is_chinese() {
                    "名称"
                } else {
                    "Name"
                }
            }
            Self::Url => {
                if language.is_chinese() {
                    "链接"
                } else {
                    "URL"
                }
            }
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Name => Self::Url,
            Self::Url => Self::Name,
        }
    }

    pub const fn previous(self) -> Self {
        self.next()
    }
}

pub struct TuiApp {
    client: ControllerClient,
    clash_verge_dir: Option<PathBuf>,
    app_config: AppConfig,
    tab_index: usize,
    groups_state: TableState,
    members_state: TableState,
    profiles_state: TableState,
    settings_state: TableState,
    groups_pane: GroupsPane,
    node_sort_mode: NodeSortMode,
    node_rows: Vec<NodeRow>,
    node_delay_cache: HashMap<String, HashMap<String, u16>>,
    profile_rows: Vec<ProfileRow>,
    profiles_repo: Option<ProfilesRepository>,
    profiles_error: Option<String>,
    profile_modal: Option<ProfileModal>,
    snapshot: Option<RuntimeSnapshot>,
    should_quit: bool,
    loading: bool,
    message: Option<String>,
    last_refresh: Option<String>,
    delay_test: Option<DelayTestTask>,
}

impl TuiApp {
    pub fn new(client: ControllerClient, clash_verge_dir: Option<PathBuf>) -> Self {
        let app_config = AppConfig::load_or_default().unwrap_or_default();
        let mut groups_state = TableState::default();
        groups_state.select(Some(0));
        let mut members_state = TableState::default();
        members_state.select(Some(0));
        let mut profiles_state = TableState::default();
        profiles_state.select(Some(0));
        let mut settings_state = TableState::default();
        settings_state.select(Some(selected_language_index(app_config.language)));

        Self {
            client,
            clash_verge_dir,
            app_config,
            tab_index: 0,
            groups_state,
            members_state,
            profiles_state,
            settings_state,
            groups_pane: GroupsPane::Groups,
            node_sort_mode: NodeSortMode::Current,
            node_rows: Vec::new(),
            node_delay_cache: HashMap::new(),
            profile_rows: Vec::new(),
            profiles_repo: None,
            profiles_error: None,
            profile_modal: None,
            snapshot: None,
            should_quit: false,
            loading: true,
            message: None,
            last_refresh: None,
            delay_test: None,
        }
    }

    pub async fn run<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> Result<()> {
        self.refresh().await;

        let tick_rate = Duration::from_secs(5);
        let mut last_tick = Instant::now();

        while !self.should_quit {
            self.poll_delay_test().await;
            terminal.draw(|frame| ui::draw(frame, self))?;

            let timeout = tick_rate
                .checked_sub(last_tick.elapsed())
                .unwrap_or(Duration::from_millis(0))
                .min(Duration::from_millis(250));

            if event::poll(timeout)? {
                if let Event::Key(key) = event::read()?
                    && key.kind == KeyEventKind::Press
                {
                    self.handle_key(key.code).await;
                }
            }

            if last_tick.elapsed() >= tick_rate {
                self.refresh().await;
                last_tick = Instant::now();
            }
        }

        Ok(())
    }

    pub fn tabs(&self) -> Tabs<'static> {
        let language = self.language();
        Tabs::new(vec![
            language.tab_home(),
            language.tab_groups(),
            language.tab_profiles(),
            language.tab_settings(),
        ])
    }

    pub fn current_tab(&self) -> usize {
        self.tab_index
    }

    pub fn language(&self) -> UiLanguage {
        self.app_config.language
    }

    pub fn snapshot(&self) -> Option<&RuntimeSnapshot> {
        self.snapshot.as_ref()
    }

    pub fn groups(&self) -> &[ProxyGroup] {
        self.snapshot
            .as_ref()
            .map(|snapshot| snapshot.groups.as_slice())
            .unwrap_or(&[])
    }

    pub fn groups_state(&mut self) -> &mut TableState {
        &mut self.groups_state
    }

    pub fn members_state(&mut self) -> &mut TableState {
        &mut self.members_state
    }

    pub fn profiles_state(&mut self) -> &mut TableState {
        &mut self.profiles_state
    }

    pub fn settings_state(&mut self) -> &mut TableState {
        &mut self.settings_state
    }

    pub fn groups_pane(&self) -> GroupsPane {
        self.groups_pane
    }

    pub fn selected_group(&self) -> Option<&ProxyGroup> {
        self.groups().get(self.groups_state.selected().unwrap_or(0))
    }

    pub fn node_sort_mode(&self) -> NodeSortMode {
        self.node_sort_mode
    }

    pub fn node_rows(&self) -> &[NodeRow] {
        &self.node_rows
    }

    pub fn profile_rows(&self) -> &[ProfileRow] {
        &self.profile_rows
    }

    pub fn selected_profile(&self) -> Option<&ProfileItem> {
        let repo = self.profiles_repo.as_ref()?;
        let uid = self.selected_profile_uid()?;
        repo.resolve(&uid).ok()
    }

    pub fn selected_profile_path(&self) -> Option<PathBuf> {
        let repo = self.profiles_repo.as_ref()?;
        let item = self.selected_profile()?;
        repo.profile_file_path(item)
    }

    pub fn selected_profile_display_name(&self) -> Option<String> {
        self.selected_profile()
            .map(|profile| display_name(profile).to_string())
            .or_else(|| {
                self.profile_rows
                    .iter()
                    .find(|profile| profile.is_current)
                    .map(|profile| profile.name.clone())
            })
    }

    pub fn highlighted_group_name(&self) -> Option<&str> {
        self.selected_group().map(|group| group.name.as_str())
    }

    pub fn highlighted_node_name(&self) -> Option<&str> {
        self.members_state
            .selected()
            .and_then(|index| self.node_rows.get(index))
            .map(|node| node.name.as_str())
            .or_else(|| {
                self.selected_group()
                    .and_then(|group| group.current.as_deref())
            })
    }

    pub fn selected_group_name(&self) -> Option<&str> {
        self.selected_profile()
            .and_then(|profile| profile.selected.first())
            .map(|selection| selection.name.as_str())
            .or_else(|| self.highlighted_group_name())
    }

    pub fn selected_node_name(&self) -> Option<&str> {
        self.selected_profile()
            .and_then(|profile| profile.selected.first())
            .map(|selection| selection.now.as_str())
            .or_else(|| self.highlighted_node_name())
    }

    pub fn profiles_error(&self) -> Option<&str> {
        self.profiles_error.as_deref()
    }

    pub fn profile_modal(&self) -> Option<&ProfileModal> {
        self.profile_modal.as_ref()
    }

    pub fn language_options(&self) -> [UiLanguage; 2] {
        UiLanguage::all()
    }

    pub fn selected_language_option(&self) -> UiLanguage {
        self.settings_state
            .selected()
            .and_then(|index| self.language_options().get(index).copied())
            .unwrap_or(self.language())
    }

    pub fn app_config_path(&self) -> Option<PathBuf> {
        AppConfig::path().ok()
    }

    pub fn status_line(&self) -> String {
        let language = self.language();
        let loading = if self.loading {
            language.loading()
        } else {
            language.ready()
        };
        let default_message = if let Some(modal) = self.profile_modal.as_ref() {
            match modal {
                ProfileModal::Form(form) => format!(
                    "{}",
                    if form.mode == ProfileFormMode::Add {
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
                    }
                ),
                ProfileModal::ConfirmDelete { .. } => {
                    if language.is_chinese() {
                        "y 确认删除  n/Esc 取消".to_string()
                    } else {
                        "y confirm delete  n/Esc cancel".to_string()
                    }
                }
            }
        } else {
            match self.current_tab() {
                1 => match self.groups_pane {
                    GroupsPane::Groups => {
                        if language.is_chinese() {
                            "j/k 选择策略组  l 进入节点  Enter 进入节点  D 测整组  r 刷新  Tab 切页  q 退出"
                                .to_string()
                        } else {
                            "j/k group  l nodes  Enter nodes  D group  r refresh  Tab page  q quit"
                                .to_string()
                        }
                    }
                    GroupsPane::Nodes => {
                        if language.is_chinese() {
                            "j/k 选择节点  Enter 切换  d 测单节点  D 测整组  s 排序  h 返回策略组  r 刷新  q 退出"
                                .to_string()
                        } else {
                            "j/k node  Enter switch  d test  D group  s sort  h groups  r refresh  q quit"
                                .to_string()
                        }
                    }
                },
                2 => {
                    if language.is_chinese() {
                        "j/k 选择  a 新增  e 编辑  u 更新  U 全量更新  d 删除  r 刷新  q 退出"
                            .to_string()
                    } else {
                        "j/k select  a add  e edit  u update  U update-all  d delete  r refresh  q quit"
                            .to_string()
                    }
                }
                3 => {
                    if language.is_chinese() {
                        "j/k 选择语言  Enter 保存  r 刷新  q 退出".to_string()
                    } else {
                        "j/k select language  Enter save  r refresh  q quit".to_string()
                    }
                }
                _ => {
                    if language.is_chinese() {
                        "Tab 切页  r 刷新  m 切换模式  q 退出".to_string()
                    } else {
                        "Tab switch  r refresh  m cycle mode  q quit".to_string()
                    }
                }
            }
        };

        let message = self.delay_test_status_message().unwrap_or_else(|| {
            self.message
                .as_deref()
                .or_else(|| {
                    if self.current_tab() == 2 {
                        self.profiles_error()
                    } else {
                        None
                    }
                })
                .unwrap_or(default_message.as_str())
                .to_string()
        });
        let refreshed = self.last_refresh.as_deref().unwrap_or("-");
        format!(
            "{loading} | {}: {refreshed} | {message}",
            language.refreshed_label()
        )
    }

    pub fn connection_label(&self) -> String {
        self.client.connection().label()
    }

    pub fn connection_source(&self) -> String {
        self.client.connection().source().to_string()
    }

    pub fn delay_spinner_frame(&self) -> Option<&'static str> {
        self.delay_test.as_ref().map(|task| {
            let index = ((task.started_at.elapsed().as_millis() / 150) as usize)
                % DELAY_SPINNER_FRAMES.len();
            DELAY_SPINNER_FRAMES[index]
        })
    }

    pub fn delay_test_badge_for_group(&self, group_name: &str) -> Option<String> {
        let task = self.delay_test.as_ref()?;
        let spinner = self.delay_spinner_frame().unwrap_or("-");
        let language = self.language();

        match &task.kind {
            DelayTestKind::Node {
                group_name: active_group,
                node_name,
            } if active_group == group_name => Some(if language.is_chinese() {
                format!("测速中 {spinner} 节点 {node_name}")
            } else {
                format!("testing {spinner} node {node_name}")
            }),
            DelayTestKind::Group {
                group_name: active_group,
                ..
            } if active_group == group_name => Some(if language.is_chinese() {
                format!("测速中 {spinner} 整组")
            } else {
                format!("testing {spinner} group")
            }),
            _ => None,
        }
    }

    pub fn is_testing_group_delay(&self, group_name: &str) -> bool {
        matches!(
            self.delay_test.as_ref().map(|task| &task.kind),
            Some(DelayTestKind::Group {
                group_name: active_group,
                ..
            }) if active_group == group_name
        )
    }

    pub fn is_testing_node_delay(&self, group_name: &str, node_name: &str) -> bool {
        matches!(
            self.delay_test.as_ref().map(|task| &task.kind),
            Some(DelayTestKind::Node {
                group_name: active_group,
                node_name: active_node,
            }) if active_group == group_name && active_node == node_name
        )
    }

    async fn handle_key(&mut self, code: KeyCode) {
        if self.profile_modal.is_some() {
            self.handle_modal_key(code).await;
            return;
        }

        match code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('r') => self.refresh().await,
            KeyCode::Tab => self.tab_index = (self.tab_index + 1) % 4,
            KeyCode::BackTab => self.tab_index = (self.tab_index + 3) % 4,
            KeyCode::Char('h') => {
                if self.current_tab() == 1 {
                    self.groups_pane = GroupsPane::Groups;
                } else {
                    self.tab_index = (self.tab_index + 3) % 4;
                }
            }
            KeyCode::Char('l') => {
                if self.current_tab() == 1 {
                    self.groups_pane = GroupsPane::Nodes;
                } else {
                    self.tab_index = (self.tab_index + 1) % 4;
                }
            }
            KeyCode::Enter => match self.current_tab() {
                1 => match self.groups_pane {
                    GroupsPane::Groups => self.groups_pane = GroupsPane::Nodes,
                    GroupsPane::Nodes => self.switch_selected_member().await,
                },
                2 => self.open_edit_profile_form(),
                3 => self.save_selected_language(),
                _ => {}
            },
            KeyCode::Char('j') | KeyCode::Down => self.select_next().await,
            KeyCode::Char('k') | KeyCode::Up => self.select_previous().await,
            KeyCode::Char('s') => {
                if self.current_tab() == 1 && self.groups_pane == GroupsPane::Nodes {
                    self.node_sort_mode = self.node_sort_mode.next();
                    self.sort_node_rows();
                    self.sync_member_selection_by_name(None);
                    self.message = Some(if self.language().is_chinese() {
                        format!("节点排序 -> {}", self.node_sort_mode.label(self.language()))
                    } else {
                        format!(
                            "node sort -> {}",
                            self.node_sort_mode.label(self.language())
                        )
                    });
                }
            }
            KeyCode::Char('d') => match self.current_tab() {
                1 if self.groups_pane == GroupsPane::Nodes => self.test_selected_node_delay().await,
                1 => {
                    self.message = Some(if self.language().is_chinese() {
                        "先按 l 进入节点列表，或直接按 D 测当前策略组".to_string()
                    } else {
                        "press l to focus nodes, or D to test the whole group".to_string()
                    })
                }
                2 => self.open_delete_profile_confirm(),
                _ => {}
            },
            KeyCode::Char('D') => {
                if self.current_tab() == 1 {
                    self.test_selected_group_delays().await;
                }
            }
            KeyCode::Char('a') => {
                if self.current_tab() == 2 {
                    self.open_add_profile_form();
                }
            }
            KeyCode::Char('e') => {
                if self.current_tab() == 2 {
                    self.open_edit_profile_form();
                }
            }
            KeyCode::Char('u') => {
                if self.current_tab() == 2 {
                    self.update_selected_profile().await;
                }
            }
            KeyCode::Char('U') => {
                if self.current_tab() == 2 {
                    self.update_all_remote_profiles().await;
                }
            }
            KeyCode::Char('m') => self.cycle_mode().await,
            _ => {}
        }
    }

    async fn handle_modal_key(&mut self, code: KeyCode) {
        match self.profile_modal.clone() {
            Some(ProfileModal::Form(_)) => self.handle_profile_form_key(code).await,
            Some(ProfileModal::ConfirmDelete { .. }) => self.handle_delete_confirm_key(code).await,
            None => {}
        }
    }

    async fn handle_profile_form_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.profile_modal = None,
            KeyCode::Tab => {
                if let Some(ProfileModal::Form(form)) = self.profile_modal.as_mut() {
                    form.next_field();
                }
            }
            KeyCode::BackTab => {
                if let Some(ProfileModal::Form(form)) = self.profile_modal.as_mut() {
                    form.previous_field();
                }
            }
            KeyCode::Enter => {
                let should_submit = matches!(
                    self.profile_modal.as_ref(),
                    Some(ProfileModal::Form(form))
                        if form.mode == ProfileFormMode::Add
                            || form.field == ProfileFormField::Url
                );
                if should_submit {
                    self.submit_profile_form().await;
                } else if let Some(ProfileModal::Form(form)) = self.profile_modal.as_mut() {
                    form.next_field();
                }
            }
            KeyCode::Backspace => {
                if let Some(ProfileModal::Form(form)) = self.profile_modal.as_mut() {
                    form.active_value_mut().pop();
                }
            }
            KeyCode::Char(character) => {
                if let Some(ProfileModal::Form(form)) = self.profile_modal.as_mut() {
                    form.active_value_mut().push(character);
                }
            }
            _ => {}
        }
    }

    async fn handle_delete_confirm_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Char('n') => self.profile_modal = None,
            KeyCode::Enter | KeyCode::Char('y') => self.confirm_delete_selected_profile().await,
            _ => {}
        }
    }

    async fn cycle_mode(&mut self) {
        let Some(current) = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.config.mode_enum())
        else {
            self.message = Some(if self.language().is_chinese() {
                "无法识别当前模式".to_string()
            } else {
                "cannot detect current mode".to_string()
            });
            return;
        };

        let next = current.next();
        match self.client.set_mode(next).await {
            Ok(()) => {
                self.message = Some(if self.language().is_chinese() {
                    format!("模式 -> {next}")
                } else {
                    format!("mode -> {next}")
                });
                self.refresh().await;
            }
            Err(error) => {
                self.message = Some(error.to_string());
            }
        }
    }

    async fn refresh(&mut self) {
        self.loading = true;
        match self.client.fetch_snapshot().await {
            Ok(snapshot) => {
                self.snapshot = Some(snapshot);
                self.sync_group_selection();
                self.refresh_node_rows().await;
                self.last_refresh = Some(timefmt::format_now());
                if self
                    .message
                    .as_deref()
                    .is_some_and(|value| value.starts_with("controller request"))
                {
                    self.message = None;
                }
            }
            Err(error) => {
                self.message = Some(error.to_string());
            }
        }
        let preferred_uid = self.selected_profile_uid();
        self.refresh_profiles_from_disk(preferred_uid);
        self.loading = false;
    }

    async fn select_next(&mut self) {
        match self.current_tab() {
            1 => match self.groups_pane {
                GroupsPane::Groups => self.select_next_group().await,
                GroupsPane::Nodes => self.select_next_member(),
            },
            2 => self.select_next_profile(),
            3 => self.select_next_language(),
            _ => {}
        }
    }

    async fn select_previous(&mut self) {
        match self.current_tab() {
            1 => match self.groups_pane {
                GroupsPane::Groups => self.select_previous_group().await,
                GroupsPane::Nodes => self.select_previous_member(),
            },
            2 => self.select_previous_profile(),
            3 => self.select_previous_language(),
            _ => {}
        }
    }

    async fn select_next_group(&mut self) {
        if self.groups().is_empty() {
            return;
        }

        let next = match self.groups_state.selected() {
            Some(index) if index + 1 < self.groups().len() => index + 1,
            _ => 0,
        };
        self.groups_state.select(Some(next));
        self.refresh_node_rows().await;
        self.focus_first_node();
    }

    async fn select_previous_group(&mut self) {
        if self.groups().is_empty() {
            return;
        }

        let previous = match self.groups_state.selected() {
            Some(0) | None => self.groups().len().saturating_sub(1),
            Some(index) => index.saturating_sub(1),
        };
        self.groups_state.select(Some(previous));
        self.refresh_node_rows().await;
        self.focus_first_node();
    }

    fn select_next_member(&mut self) {
        if self.node_rows.is_empty() {
            return;
        }

        let next = match self.members_state.selected() {
            Some(index) if index + 1 < self.node_rows.len() => index + 1,
            _ => 0,
        };
        self.members_state.select(Some(next));
    }

    fn select_previous_member(&mut self) {
        if self.node_rows.is_empty() {
            return;
        }

        let previous = match self.members_state.selected() {
            Some(0) | None => self.node_rows.len().saturating_sub(1),
            Some(index) => index.saturating_sub(1),
        };
        self.members_state.select(Some(previous));
    }

    fn select_next_profile(&mut self) {
        if self.profile_rows.is_empty() {
            return;
        }

        let next = match self.profiles_state.selected() {
            Some(index) if index + 1 < self.profile_rows.len() => index + 1,
            _ => 0,
        };
        self.profiles_state.select(Some(next));
    }

    fn select_previous_profile(&mut self) {
        if self.profile_rows.is_empty() {
            return;
        }

        let previous = match self.profiles_state.selected() {
            Some(0) | None => self.profile_rows.len().saturating_sub(1),
            Some(index) => index.saturating_sub(1),
        };
        self.profiles_state.select(Some(previous));
    }

    fn select_next_language(&mut self) {
        let options = self.language_options();
        let next = match self.settings_state.selected() {
            Some(index) if index + 1 < options.len() => index + 1,
            _ => 0,
        };
        self.settings_state.select(Some(next));
    }

    fn select_previous_language(&mut self) {
        let options = self.language_options();
        let previous = match self.settings_state.selected() {
            Some(0) | None => options.len().saturating_sub(1),
            Some(index) => index.saturating_sub(1),
        };
        self.settings_state.select(Some(previous));
    }

    fn save_selected_language(&mut self) {
        let selected = self.selected_language_option();
        if self.app_config.language == selected {
            self.message = Some(if selected.is_chinese() {
                "当前已经是简体中文".to_string()
            } else {
                "English is already active".to_string()
            });
            return;
        }

        self.app_config.language = selected;
        match self.app_config.save() {
            Ok(()) => {
                self.settings_state
                    .select(Some(selected_language_index(self.app_config.language)));
                self.message = Some(if selected.is_chinese() {
                    "语言已切换为简体中文".to_string()
                } else {
                    "language switched to English".to_string()
                });
            }
            Err(error) => {
                self.message = Some(if self.language().is_chinese() {
                    format!("保存语言设置失败: {error}")
                } else {
                    format!("failed to save language setting: {error}")
                });
            }
        }
    }

    async fn switch_selected_member(&mut self) {
        let Some(group) = self.selected_group().cloned() else {
            return;
        };
        let Some(index) = self.members_state.selected() else {
            self.message = Some(if self.language().is_chinese() {
                "未选择节点".to_string()
            } else {
                "no node selected".to_string()
            });
            return;
        };
        let Some(node) = self.node_rows.get(index).map(|item| item.name.clone()) else {
            self.message = Some(if self.language().is_chinese() {
                "未选择节点".to_string()
            } else {
                "no node selected".to_string()
            });
            return;
        };

        match self.client.set_proxy(&group.name, &node).await {
            Ok(()) => {
                self.message = Some(if self.language().is_chinese() {
                    format!("{} -> {}", group.name, node)
                } else {
                    format!("{} -> {}", group.name, node)
                });
                self.refresh().await;
            }
            Err(error) => {
                self.message = Some(error.to_string());
            }
        }
    }

    async fn test_selected_node_delay(&mut self) {
        if self.delay_test.is_some() {
            self.message = Some(if self.language().is_chinese() {
                "已有测速任务正在进行".to_string()
            } else {
                "a delay test is already running".to_string()
            });
            return;
        }

        let Some(group_name) = self.selected_group().map(|group| group.name.clone()) else {
            self.message = Some(if self.language().is_chinese() {
                "未选择策略组".to_string()
            } else {
                "no proxy group selected".to_string()
            });
            return;
        };
        let Some(index) = self.members_state.selected() else {
            self.message = Some(if self.language().is_chinese() {
                "未选择节点".to_string()
            } else {
                "no node selected".to_string()
            });
            return;
        };
        let Some(node_name) = self.node_rows.get(index).map(|item| item.name.clone()) else {
            self.message = Some(if self.language().is_chinese() {
                "未选择节点".to_string()
            } else {
                "no node selected".to_string()
            });
            return;
        };

        let client = self.client.clone();
        let task_group_name = group_name.clone();
        let task_node_name = node_name.clone();
        self.delay_test = Some(DelayTestTask {
            kind: DelayTestKind::Node {
                group_name,
                node_name,
            },
            started_at: Instant::now(),
            handle: tokio::spawn(async move {
                let delay = client
                    .get_proxy_delay(&task_node_name, DELAY_TEST_URL, DELAY_TEST_TIMEOUT_MS)
                    .await?;
                Ok(DelayTestResult::Node {
                    group_name: task_group_name,
                    node_name: task_node_name,
                    delay,
                })
            }),
        });
    }

    async fn test_selected_group_delays(&mut self) {
        if self.delay_test.is_some() {
            self.message = Some(if self.language().is_chinese() {
                "已有测速任务正在进行".to_string()
            } else {
                "a delay test is already running".to_string()
            });
            return;
        }

        let Some(group) = self.selected_group().cloned() else {
            self.message = Some(if self.language().is_chinese() {
                "未选择策略组".to_string()
            } else {
                "no proxy group selected".to_string()
            });
            return;
        };

        let preferred_name = self
            .members_state
            .selected()
            .and_then(|index| self.node_rows.get(index))
            .map(|row| row.name.clone());

        let client = self.client.clone();
        let group_name = group.name.clone();
        let task_group_name = group_name.clone();
        self.delay_test = Some(DelayTestTask {
            kind: DelayTestKind::Group {
                group_name,
                preferred_name: preferred_name.clone(),
            },
            started_at: Instant::now(),
            handle: tokio::spawn(async move {
                let delays = client
                    .get_group_delays(&task_group_name, DELAY_TEST_URL, DELAY_TEST_TIMEOUT_MS)
                    .await?;
                Ok(DelayTestResult::Group {
                    group_name: task_group_name,
                    delays,
                    preferred_name,
                })
            }),
        });
    }

    fn apply_delay_results(
        &mut self,
        group_name: &str,
        delays: &HashMap<String, u16>,
        preferred_name: Option<String>,
    ) {
        let cache = self
            .node_delay_cache
            .entry(group_name.to_string())
            .or_default();
        for (node, delay) in delays {
            cache.insert(node.clone(), *delay);
        }

        if self.selected_group().map(|group| group.name.as_str()) != Some(group_name) {
            return;
        }

        for row in &mut self.node_rows {
            if let Some(delay) = delays.get(&row.name) {
                row.delay = Some(*delay);
                row.alive = true;
            }
        }

        self.sort_node_rows();
        self.sync_member_selection_by_name(preferred_name);
    }

    fn open_add_profile_form(&mut self) {
        self.profile_modal = Some(ProfileModal::Form(ProfileFormState {
            mode: ProfileFormMode::Add,
            uid: None,
            name: String::new(),
            url: String::new(),
            field: ProfileFormField::Url,
        }));
    }

    fn open_edit_profile_form(&mut self) {
        let Some(profile) = self.selected_profile().cloned() else {
            self.message = Some(if self.language().is_chinese() {
                "未选择订阅".to_string()
            } else {
                "no profile selected".to_string()
            });
            return;
        };

        if profile.kind != "remote" {
            self.message = Some(if self.language().is_chinese() {
                "只有远程订阅可以编辑".to_string()
            } else {
                "only remote subscriptions can be edited".to_string()
            });
            return;
        }

        self.profile_modal = Some(ProfileModal::Form(ProfileFormState {
            mode: ProfileFormMode::Edit,
            uid: Some(profile.uid.clone()),
            name: display_name(&profile).to_string(),
            url: profile.url.unwrap_or_default(),
            field: ProfileFormField::Name,
        }));
    }

    fn open_delete_profile_confirm(&mut self) {
        let Some(profile) = self.selected_profile().cloned() else {
            self.message = Some(if self.language().is_chinese() {
                "未选择订阅".to_string()
            } else {
                "no profile selected".to_string()
            });
            return;
        };

        self.profile_modal = Some(ProfileModal::ConfirmDelete {
            uid: profile.uid.clone(),
            name: display_name(&profile).to_string(),
        });
    }

    async fn submit_profile_form(&mut self) {
        let Some(ProfileModal::Form(form)) = self.profile_modal.take() else {
            return;
        };

        if let Err(error) = self.ensure_profiles_loaded() {
            self.profile_modal = Some(ProfileModal::Form(form));
            self.message = Some(error.to_string());
            return;
        }

        let proxy_url = self.runtime_proxy_url();
        let result = match form.mode {
            ProfileFormMode::Add => {
                let created = {
                    let repo = self
                        .profiles_repo
                        .as_mut()
                        .ok_or_else(|| anyhow!("profiles repository unavailable"));
                    match repo {
                        Ok(repo) => repo.add_remote(&form.url, proxy_url.as_deref()).await,
                        Err(error) => Err(error),
                    }
                };
                created.map(|(uid, name)| {
                    (
                        uid,
                        if self.language().is_chinese() {
                            format!("已新增订阅: {name}")
                        } else {
                            format!("subscription added: {name}")
                        },
                    )
                })
            }
            ProfileFormMode::Edit => {
                let uid = form.uid.clone().unwrap_or_default();
                let name = form.name.clone();
                let result = {
                    let repo = self
                        .profiles_repo
                        .as_mut()
                        .ok_or_else(|| anyhow!("profiles repository unavailable"));
                    match repo {
                        Ok(repo) => {
                            repo.edit_remote(&uid, &form.name, &form.url, proxy_url.as_deref())
                                .await
                        }
                        Err(error) => Err(error),
                    }
                };
                result.map(|_| {
                    (
                        uid,
                        if self.language().is_chinese() {
                            format!("已保存订阅: {name}")
                        } else {
                            format!("subscription saved: {name}")
                        },
                    )
                })
            }
        };

        match result {
            Ok((selected_uid, message)) => {
                self.refresh_profiles_from_disk(Some(selected_uid));
                self.message = Some(message);
            }
            Err(error) => {
                self.profile_modal = Some(ProfileModal::Form(form));
                self.message = Some(error.to_string());
            }
        }
    }

    async fn confirm_delete_selected_profile(&mut self) {
        let Some(ProfileModal::ConfirmDelete { uid, name }) = self.profile_modal.take() else {
            return;
        };

        if let Err(error) = self.ensure_profiles_loaded() {
            self.profile_modal = Some(ProfileModal::ConfirmDelete { uid, name });
            self.message = Some(error.to_string());
            return;
        }

        let delete_result = {
            let repo = self
                .profiles_repo
                .as_mut()
                .ok_or_else(|| anyhow!("profiles repository unavailable"));
            match repo {
                Ok(repo) => repo.delete_profile(&uid),
                Err(error) => Err(error),
            }
        };

        match delete_result {
            Ok(display) => {
                self.refresh_profiles_from_disk(None);
                self.message = Some(if self.language().is_chinese() {
                    format!("已删除订阅: {display}")
                } else {
                    format!("profile deleted: {display}")
                });
            }
            Err(error) => {
                self.profile_modal = Some(ProfileModal::ConfirmDelete { uid, name });
                self.message = Some(error.to_string());
            }
        }
    }

    async fn update_selected_profile(&mut self) {
        let Some(profile) = self.selected_profile().cloned() else {
            self.message = Some(if self.language().is_chinese() {
                "未选择订阅".to_string()
            } else {
                "no profile selected".to_string()
            });
            return;
        };

        if profile.kind != "remote" {
            self.message = Some(if self.language().is_chinese() {
                "只有远程订阅可以更新".to_string()
            } else {
                "only remote subscriptions can be updated".to_string()
            });
            return;
        }

        if let Err(error) = self.ensure_profiles_loaded() {
            self.message = Some(error.to_string());
            return;
        }

        let proxy_url = self.runtime_proxy_url();
        let update_result = {
            let repo = self
                .profiles_repo
                .as_mut()
                .ok_or_else(|| anyhow!("profiles repository unavailable"));
            match repo {
                Ok(repo) => repo.update_remote(&profile.uid, proxy_url.as_deref()).await,
                Err(error) => Err(error),
            }
        };

        match update_result {
            Ok(()) => {
                self.refresh_profiles_from_disk(Some(profile.uid.clone()));
                self.message = Some(if self.language().is_chinese() {
                    format!("已更新订阅: {}", display_name(&profile))
                } else {
                    format!("subscription updated: {}", display_name(&profile))
                });
            }
            Err(error) => {
                self.message = Some(error.to_string());
            }
        }
    }

    async fn update_all_remote_profiles(&mut self) {
        if let Err(error) = self.ensure_profiles_loaded() {
            self.message = Some(error.to_string());
            return;
        }

        let targets = self
            .profiles_repo
            .as_ref()
            .map(|repo| {
                repo.main_profiles()
                    .into_iter()
                    .filter(|item| item.kind == "remote")
                    .map(|item| (item.uid.clone(), display_name(item).to_string()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        if targets.is_empty() {
            self.message = Some(if self.language().is_chinese() {
                "没有远程订阅".to_string()
            } else {
                "no remote subscriptions".to_string()
            });
            return;
        }

        let proxy_url = self.runtime_proxy_url();
        let mut success = 0usize;
        let mut first_error = None;

        if let Some(repo) = self.profiles_repo.as_mut() {
            for (uid, _) in &targets {
                match repo.update_remote(uid, proxy_url.as_deref()).await {
                    Ok(()) => success += 1,
                    Err(error) => {
                        if first_error.is_none() {
                            first_error = Some(error.to_string());
                        }
                    }
                }
            }
        }

        let preferred_uid = self.selected_profile_uid();
        self.refresh_profiles_from_disk(preferred_uid);
        self.message = Some(match first_error {
            Some(error) => format!(
                "{}",
                if self.language().is_chinese() {
                    format!("已更新 {success}/{} 个订阅 | {error}", targets.len())
                } else {
                    format!(
                        "updated {success}/{} subscriptions | {error}",
                        targets.len()
                    )
                }
            ),
            None => {
                if self.language().is_chinese() {
                    format!("已更新 {} 个订阅", targets.len())
                } else {
                    format!("updated {} subscriptions", targets.len())
                }
            }
        });
    }

    fn ensure_profiles_loaded(&mut self) -> Result<()> {
        if self.profiles_repo.is_some() {
            return Ok(());
        }

        self.refresh_profiles_from_disk(self.selected_profile_uid());
        if self.profiles_repo.is_some() {
            Ok(())
        } else {
            Err(anyhow!(self.profiles_error.clone().unwrap_or_else(|| {
                "profiles repository unavailable".to_string()
            })))
        }
    }

    fn refresh_profiles_from_disk(&mut self, preferred_uid: Option<String>) {
        let Some(root) = self.clash_verge_dir.clone() else {
            self.profiles_repo = None;
            self.profile_rows.clear();
            self.profiles_state.select(None);
            self.profiles_error = Some(if self.language().is_chinese() {
                "Clash Verge 配置目录不可用".to_string()
            } else {
                "Clash Verge config directory unavailable".to_string()
            });
            return;
        };

        match ProfilesRepository::load(root) {
            Ok(repo) => {
                self.profiles_repo = Some(repo);
                self.profiles_error = None;
                self.sync_profile_rows(preferred_uid);
            }
            Err(error) => {
                self.profiles_repo = None;
                self.profile_rows.clear();
                self.profiles_state.select(None);
                self.profiles_error = Some(error.to_string());
            }
        }
    }

    fn sync_profile_rows(&mut self, preferred_uid: Option<String>) {
        let Some(repo) = self.profiles_repo.as_ref() else {
            self.profile_rows.clear();
            self.profiles_state.select(None);
            return;
        };

        let mut rows = repo
            .main_profiles()
            .into_iter()
            .map(|item| ProfileRow {
                uid: item.uid.clone(),
                name: display_name(item).to_string(),
                kind: item.kind.clone(),
                updated: item.updated,
                is_current: is_current(repo, item),
            })
            .collect::<Vec<_>>();

        rows.sort_by(|left, right| {
            right
                .is_current
                .cmp(&left.is_current)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.uid.cmp(&right.uid))
        });

        self.profile_rows = rows;
        self.sync_profile_selection(preferred_uid);
    }

    fn sync_profile_selection(&mut self, preferred_uid: Option<String>) {
        if self.profile_rows.is_empty() {
            self.profiles_state.select(None);
            return;
        }

        if let Some(uid) = preferred_uid
            && let Some(index) = self.profile_rows.iter().position(|row| row.uid == uid)
        {
            self.profiles_state.select(Some(index));
            return;
        }

        if let Some(index) = self.profile_rows.iter().position(|row| row.is_current) {
            self.profiles_state.select(Some(index));
            return;
        }

        let current = self.profiles_state.selected().unwrap_or(0);
        let bounded = current.min(self.profile_rows.len().saturating_sub(1));
        self.profiles_state.select(Some(bounded));
    }

    fn selected_profile_uid(&self) -> Option<String> {
        let index = self.profiles_state.selected()?;
        self.profile_rows.get(index).map(|row| row.uid.clone())
    }

    fn runtime_proxy_url(&self) -> Option<String> {
        let config = self.snapshot.as_ref()?.config.clone();
        config
            .mixed_port
            .or(config.port)
            .map(|port| format!("http://127.0.0.1:{port}"))
    }

    fn sync_group_selection(&mut self) {
        if self.groups().is_empty() {
            self.groups_state.select(None);
            return;
        }

        let current = self.groups_state.selected().unwrap_or(0);
        let bounded = current.min(self.groups().len().saturating_sub(1));
        self.groups_state.select(Some(bounded));
    }

    async fn refresh_node_rows(&mut self) {
        let Some(group) = self.selected_group().cloned() else {
            self.node_rows.clear();
            self.members_state.select(None);
            return;
        };

        if group.members.is_empty() {
            self.node_rows.clear();
            self.members_state.select(None);
            return;
        }

        let selected_name = self
            .members_state
            .selected()
            .and_then(|index| self.node_rows.get(index))
            .map(|row| row.name.clone());
        let cached_delays = self.node_delay_cache.get(&group.name).cloned();

        let (detail_result, connections_result) = tokio::join!(
            self.client.get_proxy_detail(&group.name),
            self.client.get_connections()
        );

        let detail = detail_result.ok();
        let connections = connections_result.ok();
        if detail.is_none() || connections.is_none() {
            self.message = Some(if self.language().is_chinese() {
                format!("{} 的节点详情未完整返回", group.name)
            } else {
                format!("partial node details unavailable for {}", group.name)
            });
        }

        self.node_rows = build_node_rows(&group, detail, connections, cached_delays.as_ref());
        self.sort_node_rows();
        self.sync_member_selection_by_name(selected_name);
    }

    fn sync_member_selection_by_name(&mut self, preferred_name: Option<String>) {
        if self.node_rows.is_empty() {
            self.members_state.select(None);
            return;
        }

        if let Some(name) = preferred_name
            && let Some(index) = self.node_rows.iter().position(|row| row.name == name)
        {
            self.members_state.select(Some(index));
            return;
        }

        if let Some(index) = self.node_rows.iter().position(|row| row.is_current) {
            self.members_state.select(Some(index));
            return;
        }

        let current = self.members_state.selected().unwrap_or(0);
        let bounded = current.min(self.node_rows.len().saturating_sub(1));
        self.members_state.select(Some(bounded));
    }

    fn focus_first_node(&mut self) {
        if self.node_rows.is_empty() {
            self.members_state.select(None);
        } else {
            self.members_state.select(Some(0));
        }
    }

    fn sort_node_rows(&mut self) {
        let mode = self.node_sort_mode;
        self.node_rows
            .sort_by(|left, right| compare_node_rows(left, right, mode));
    }

    async fn poll_delay_test(&mut self) {
        let Some(is_finished) = self
            .delay_test
            .as_ref()
            .map(|task| task.handle.is_finished())
        else {
            return;
        };
        if !is_finished {
            return;
        }

        let Some(task) = self.delay_test.take() else {
            return;
        };

        match task.handle.await {
            Ok(Ok(DelayTestResult::Node {
                group_name,
                node_name,
                delay,
            })) => {
                let mut delays = HashMap::new();
                delays.insert(node_name.clone(), delay);
                self.apply_delay_results(&group_name, &delays, Some(node_name.clone()));
                self.message = Some(if self.language().is_chinese() {
                    format!("延迟测试 {} -> {}ms", node_name, delay)
                } else {
                    format!("delay {} -> {}ms", node_name, delay)
                });
            }
            Ok(Ok(DelayTestResult::Group {
                group_name,
                delays,
                preferred_name,
            })) => {
                let tested = delays.len();
                self.apply_delay_results(&group_name, &delays, preferred_name);
                self.message = Some(if self.language().is_chinese() {
                    format!("已完成 {} 的 {} 个节点延迟测试", group_name, tested)
                } else {
                    format!("delay tested {} nodes in {}", tested, group_name)
                });
            }
            Ok(Err(error)) => {
                self.message = Some(error.to_string());
            }
            Err(error) => {
                self.message = Some(if self.language().is_chinese() {
                    format!("测速任务异常结束: {error}")
                } else {
                    format!("delay task terminated unexpectedly: {error}")
                });
            }
        }
    }

    fn delay_test_status_message(&self) -> Option<String> {
        let task = self.delay_test.as_ref()?;
        let spinner = self.delay_spinner_frame().unwrap_or("-");
        let language = self.language();

        match &task.kind {
            DelayTestKind::Node { node_name, .. } => Some(if language.is_chinese() {
                format!("{spinner} 正在测速节点: {node_name}")
            } else {
                format!("{spinner} testing node: {node_name}")
            }),
            DelayTestKind::Group {
                group_name,
                preferred_name,
            } => Some(if language.is_chinese() {
                match preferred_name {
                    Some(node_name) => {
                        format!("{spinner} 正在测速策略组: {group_name} | 当前节点: {node_name}")
                    }
                    None => format!("{spinner} 正在测速策略组: {group_name}"),
                }
            } else {
                match preferred_name {
                    Some(node_name) => {
                        format!("{spinner} testing group: {group_name} | current node: {node_name}")
                    }
                    None => format!("{spinner} testing group: {group_name}"),
                }
            }),
        }
    }
}

fn build_node_rows(
    group: &ProxyGroup,
    detail: Option<ProxyDetail>,
    connections: Option<ConnectionsResponse>,
    cached_delays: Option<&HashMap<String, u16>>,
) -> Vec<NodeRow> {
    let counts = build_connection_counts(group, connections);
    let extras = detail
        .as_ref()
        .map(|item| &item.extra)
        .cloned()
        .unwrap_or_default();

    group
        .members
        .iter()
        .map(|member| {
            let extra = extras.get(member);
            let cached_delay = cached_delays.and_then(|values| values.get(member).copied());
            let delay = extra
                .and_then(|item| {
                    item.history
                        .iter()
                        .rev()
                        .find(|history| history.delay > 0)
                        .map(|history| history.delay)
                })
                .or(cached_delay);

            NodeRow {
                name: member.clone(),
                alive: extra.map(|item| item.alive).unwrap_or(false),
                delay,
                cnt: counts.get(member).copied().unwrap_or(0),
                is_current: group.current.as_deref() == Some(member.as_str()),
            }
        })
        .collect()
}

fn build_connection_counts(
    group: &ProxyGroup,
    connections: Option<ConnectionsResponse>,
) -> HashMap<String, usize> {
    let member_set = group.members.iter().cloned().collect::<HashSet<_>>();
    let mut counts = HashMap::<String, usize>::new();

    let Some(connections) = connections.and_then(|item| item.connections) else {
        return counts;
    };

    for connection in connections {
        let matched = connection
            .chains
            .into_iter()
            .filter(|chain| member_set.contains(chain))
            .collect::<HashSet<_>>();

        for item in matched {
            *counts.entry(item).or_default() += 1;
        }
    }

    counts
}

fn compare_node_rows(left: &NodeRow, right: &NodeRow, mode: NodeSortMode) -> Ordering {
    let current_first = right.is_current.cmp(&left.is_current);

    match mode {
        NodeSortMode::Current => current_first
            .then_with(|| right.cnt.cmp(&left.cnt))
            .then_with(|| compare_delay(left.delay, right.delay))
            .then_with(|| left.name.cmp(&right.name)),
        NodeSortMode::Count => right
            .cnt
            .cmp(&left.cnt)
            .then_with(|| current_first)
            .then_with(|| compare_delay(left.delay, right.delay))
            .then_with(|| left.name.cmp(&right.name)),
        NodeSortMode::Delay => compare_delay(left.delay, right.delay)
            .then_with(|| current_first)
            .then_with(|| right.cnt.cmp(&left.cnt))
            .then_with(|| left.name.cmp(&right.name)),
        NodeSortMode::Name => left
            .name
            .cmp(&right.name)
            .then_with(|| current_first)
            .then_with(|| right.cnt.cmp(&left.cnt))
            .then_with(|| compare_delay(left.delay, right.delay)),
    }
}

fn compare_delay(left: Option<u16>, right: Option<u16>) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => left.cmp(&right),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn selected_language_index(language: UiLanguage) -> usize {
    UiLanguage::all()
        .iter()
        .position(|item| *item == language)
        .unwrap_or(0)
}
