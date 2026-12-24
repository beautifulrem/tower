//! What a run's engine is started with: the contract the agent sees, its
//! environment, sandbox, model and session.

use super::*;

/// The contract as the agent sees it: without the criteria that run
/// held-out tests (their commands would say where the tests live).
pub(crate) fn agent_contract(inner: &Inner, goal: &tower_store::GoalRecord) -> tower_core::Contract {
    let holdout = inner.store(|s| s.project(&goal.project_id)).map(|p| p.holdout_files).unwrap_or_default();
    let mut c = goal.contract.clone();
    c.criteria.retain(|cr| match &cr.kind {
        tower_core::CriterionKind::Exec { command, .. } => !crate::verify::names_held_out(&holdout, command),
        _ => true,
    });
    c
}

/// `engine_id`: the engine this run starts (`Inner::engine_of`).
pub(super) fn engine_config(
    inner: &Inner,
    goal: &tower_store::GoalRecord,
    ws: &Path,
    engine_id: &str,
) -> Result<EngineConfig> {
    let bridged = crate::acp_adapter::is_acp(engine_id)
        && !Path::new(&goal.project_root).starts_with(real(&inner.paths.demo_projects()));
    let program = if bridged {
        let bridge = inner.paths.extension_dir().join("acp.ts");
        bridge.is_file().then_some(bridge).ok_or_else(|| {
            invalid(tr!(
                inner.lang(),
                "找不到 Tower 的 ACP 桥接脚本（extensions/tower-goal/acp.ts）",
                "Tower's ACP bridge script (extensions/tower-goal/acp.ts) was not found"
            ))
        })?
    } else {
        inner.engine_program(goal).ok_or_else(|| {
            invalid(tr!(inner.lang(), "没有找到 pi，请在设置中指定路径", "Pi was not found; set its path in Settings"))
        })?
    };
    let settings = inner.settings();
    let goal_dir = inner.paths.goal_dir(&goal.id);
    let tmp = inner.paths.tmp(&goal.id);
    let attachments_dir = goal_dir.join("attachments");
    std::fs::create_dir_all(&goal_dir)?;
    std::fs::create_dir_all(&tmp)?;
    std::fs::create_dir_all(&attachments_dir)?;
    std::fs::create_dir_all(inner.paths.sessions(&goal.id))?;
    let contract_path = goal_dir.join("contract.json");
    let visible = agent_contract(inner, goal);
    std::fs::write(&contract_path, serde_json::to_vec_pretty(&visible).map_err(|e| invalid(e.to_string()))?)?;

    let ws_real = real(ws);
    let tmp_real = real(&tmp);
    let attachments_real = real(&attachments_dir);
    let trust = crate::acp_adapter::trust_level(engine_id);
    // The bridge runs the adapter of the engine the goal names, or nothing: an
    // engine that is unknown or not installed here never falls back to another
    // engine's adapter, whose trust tier the goal does not show (F-034).
    // Only an engine named exactly as its profile (and as the goal names it): the tier the interface shows is
    // looked up by that exact name, so a variant ("Codex", " codex") would show one tier and run another.
    let named = !bridged
        || (crate::acp_adapter::profile(engine_id).is_some_and(|p| p.id == engine_id)
            && (goal.contract.engine.is_empty() || goal.contract.engine == engine_id));
    let acp_agent = if bridged {
        Some(named.then(|| crate::acp_adapter::resolve_acp_command(inner, engine_id)).flatten().ok_or_else(|| {
            let wanted = crate::acp_adapter::profile(engine_id)
                .map(|p| p.binary_candidates.join(", "))
                .filter(|b| !b.is_empty())
                .map_or_else(|| engine_id.trim().to_string(), |b| format!("{} ({b})", engine_id.trim()));
            invalid(tr!(inner.lang(), "启动引擎失败：{wanted}", "Could not start the engine: {wanted}"))
        })?)
    } else {
        None
    };
    let mut env = inner.env.pairs();
    env.extend([
        ("TOWER_GOAL_ID".to_string(), goal.id.clone()),
        ("TOWER_WORKSPACE".into(), ws_real.display().to_string()),
        ("TOWER_CONTRACT".into(), contract_path.display().to_string()),
        ("TOWER_TMP".into(), tmp_real.display().to_string()),
        ("TOWER_ATTACHMENTS_DIR".into(), attachments_real.display().to_string()),
        // The language of the extension's approval reasons and options.
        ("TOWER_LANG".into(), settings.lang().code().into()),
        // Whether the agent's shell keeps proxy variables (off: stripped).
        ("TOWER_NETWORK".into(), if goal.contract.network { "1" } else { "0" }.into()),
        // Generic ACP engine selection & Trust Gate tier (ignored by Pi).
        ("TOWER_ENGINE".into(), engine_id.to_string()),
        ("TOWER_ENGINE_TRUST".into(), trust.as_str().into()),
        ("PI_OFFLINE".into(), "1".into()),
    ]);
    env.extend(acp_agent.map(|a| ("TOWER_ACP_AGENT".to_string(), a)));
    if let Ok(helper) = std::env::var(crate::fs_helper::ENV_FS_HELPER)
        && !helper.trim().is_empty()
    {
        env.push((crate::fs_helper::ENV_FS_HELPER.into(), helper));
    }
    let jail = agent_jail(inner, goal, ws, &tmp, "agent", goal.contract.network)?;
    // Record dynamically allocated port block once per allocation.
    let current_port = inner.read_store(|s| s.summary(&goal.id)).ok().and_then(|s| s.port_base);
    match crate::ports_pool::get_for_root(&inner.paths.root, &goal.id) {
        Some(alloc) if current_port != Some(alloc.base) => {
            let _ = inner.append(&goal.id, EventKind::PortBlockAllocated { base: alloc.base, count: alloc.count });
        }
        Some(_) => {}
        None => {
            let note = tr!(
                inner.lang(),
                "没有分到端口块，这次运行没有 TOWER_PORT_* 变量；结束的目标会让出端口块",
                "Tower could reserve no ports for this goal, so this run has no TOWER_PORT_* variables; goals that end give theirs back"
            );
            let _ = inner.append(&goal.id, EventKind::tower_note(note));
        }
    }
    // The agent's shell and file tools inherit the private caches.
    env.extend(jail.env.into_iter().filter(|(k, _)| k != "TMPDIR"));
    if let Some(profile) = jail.profile {
        env.push(("TOWER_SANDBOX_PROFILE".into(), profile.display().to_string()));
    }
    let (model, escalated) = inner.effective_model_for(goal, goal.rework_cycles);
    let current_escalated = inner.read_store(|s| s.detail(&goal.id)).ok().and_then(|d| d.escalated_model);
    if escalated
        && let Some(ref to_model) = model
        && current_escalated.as_deref() != Some(to_model.as_str())
    {
        let from_model = if !goal.contract.model.trim().is_empty() {
            goal.contract.model.clone()
        } else {
            settings.default_model.clone()
        };
        let _ = inner.append(
            &goal.id,
            EventKind::ModelEscalated { from_model, to_model: to_model.clone(), rework_cycle: goal.rework_cycles },
        );
    }
    let thinking = Some(goal.contract.thinking.clone())
        .filter(|m| !m.is_empty())
        .or_else(|| Some(settings.default_thinking.clone()).filter(|m| !m.is_empty()));
    Ok(EngineConfig {
        program,
        cwd: ws.to_path_buf(),
        session_dir: inner.paths.sessions(&goal.id),
        // Only the engine that wrote a session resumes it (ADR-243): Pi's
        // transcript is not the ACP bridge's to load or write, nor the reverse.
        resume_session: super::session::resumable(inner, goal, engine_id),
        extensions: inner.extensions(&settings),
        load_user_extensions: settings.load_user_extensions,
        model,
        thinking,
        append_system_prompt: Some({
            let project = inner.store(|s| s.project(&goal.project_id))?;
            prompts::system_section(
                &goal.id,
                &[("User memory", settings.user_memory.as_str()), ("Project memory", project.memory.as_str())],
                settings.agent_language(),
            )
        }),
        env,
    })
}
