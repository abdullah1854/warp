use super::*;

use uuid::Uuid;
use warpui::{App, EntityId};

fn test_agent(name: &str, role: SwarmAgentRole) -> SwarmAgent {
    SwarmAgent::new(
        EntityId::new(),
        AIConversationId::new(),
        name,
        role,
        SwarmAgentStatus::Idle,
    )
}

#[test]
fn default_swarm_launch_specs_are_role_specific() {
    let specs = default_swarm_agent_launch_specs("ship a safer parser");
    let names = specs
        .iter()
        .map(|spec| spec.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(names, vec!["Planner", "Builder", "Tester", "Reviewer"]);
    assert!(specs
        .iter()
        .all(|spec| spec.prompt.contains("ship a safer parser")));
    assert!(specs
        .iter()
        .all(|spec| spec.prompt.contains("SWARM REPORT")));
    assert!(specs
        .iter()
        .all(|spec| spec.prompt.contains("Use evidence before conclusions")));
    assert!(specs
        .iter()
        .any(|spec| matches!(spec.role, SwarmAgentRole::Tester)));
}

#[test]
fn swarm_agent_status_tracks_conversation_status() {
    assert_eq!(
        SwarmAgentStatus::from_conversation_status(&ConversationStatus::InProgress),
        SwarmAgentStatus::Thinking
    );
    assert_eq!(
        SwarmAgentStatus::from_conversation_status(&ConversationStatus::Success),
        SwarmAgentStatus::Completed
    );
    assert_eq!(
        SwarmAgentStatus::from_conversation_status(&ConversationStatus::Error),
        SwarmAgentStatus::Error
    );
    assert_eq!(
        SwarmAgentStatus::from_conversation_status(&ConversationStatus::Cancelled),
        SwarmAgentStatus::Cancelled
    );
    assert_eq!(
        SwarmAgentStatus::from_conversation_status(&ConversationStatus::Blocked {
            blocked_action: "approve command".to_string(),
        }),
        SwarmAgentStatus::BlockedOnUser
    );
}

#[test]
fn swarm_lifecycle_status_prioritizes_attention_states() {
    let mut swarm = AgentSwarm {
        id: SwarmId(Uuid::new_v4()),
        task_description: "task".to_string(),
        agents: vec![
            SwarmAgent::new(
                EntityId::new(),
                AIConversationId::new(),
                "Planner",
                SwarmAgentRole::Planner,
                SwarmAgentStatus::Completed,
            ),
            SwarmAgent::new(
                EntityId::new(),
                AIConversationId::new(),
                "Builder",
                SwarmAgentRole::Builder,
                SwarmAgentStatus::Thinking,
            ),
        ],
        is_paused: false,
    };

    assert_eq!(swarm.lifecycle_status(), SwarmLifecycleStatus::Running);
    assert_eq!(swarm.progress_label(), "1/2 complete");

    swarm.agents[1].status = SwarmAgentStatus::BlockedOnUser;
    assert_eq!(swarm.lifecycle_status(), SwarmLifecycleStatus::Blocked);

    swarm.agents[1].status = SwarmAgentStatus::Error;
    assert_eq!(
        swarm.lifecycle_status(),
        SwarmLifecycleStatus::NeedsAttention
    );

    swarm.agents[1].status = SwarmAgentStatus::Cancelled;
    assert_eq!(
        swarm.lifecycle_status(),
        SwarmLifecycleStatus::NeedsAttention
    );

    swarm.is_paused = true;
    assert_eq!(swarm.lifecycle_status(), SwarmLifecycleStatus::Paused);

    swarm.is_paused = false;
    swarm.agents[1].status = SwarmAgentStatus::Completed;
    assert_eq!(swarm.lifecycle_status(), SwarmLifecycleStatus::Complete);
}

#[test]
fn current_swarm_controls_target_latest_swarm() {
    App::test((), |mut app| async move {
        let coordinator = app.add_model(|_| SwarmCoordinator::new());

        let first_swarm_id = coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.start_swarm(
                "first task".to_string(),
                vec![test_agent("Planner", SwarmAgentRole::Planner)],
                ctx,
            )
        });
        let second_swarm_id = coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.start_swarm(
                "second task".to_string(),
                vec![test_agent("Reviewer", SwarmAgentRole::Reviewer)],
                ctx,
            )
        });

        coordinator.read(&app, |coordinator, _| {
            assert_eq!(coordinator.current_swarm_id(), Some(second_swarm_id));
            assert_eq!(
                coordinator
                    .current_swarm()
                    .map(|swarm| swarm.task_description.as_str()),
                Some("second task")
            );
        });

        assert!(coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.pause_current_swarm(ctx)
        }));
        assert!(!coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.pause_current_swarm(ctx)
        }));
        coordinator.read(&app, |coordinator, _| {
            assert!(!coordinator.swarm(first_swarm_id).unwrap().is_paused);
            assert!(coordinator.swarm(second_swarm_id).unwrap().is_paused);
        });

        assert!(coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.resume_current_swarm(ctx)
        }));
        assert!(!coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.resume_current_swarm(ctx)
        }));
        coordinator.read(&app, |coordinator, _| {
            assert!(!coordinator.swarm(second_swarm_id).unwrap().is_paused);
        });

        assert!(coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.end_current_swarm(ctx)
        }));
        coordinator.read(&app, |coordinator, _| {
            assert!(coordinator.swarm(second_swarm_id).is_none());
            assert_eq!(coordinator.current_swarm_id(), Some(first_swarm_id));
        });
    });
}

#[test]
fn updates_agent_status_by_conversation_across_swarms() {
    App::test((), |mut app| async move {
        let coordinator = app.add_model(|_| SwarmCoordinator::new());
        let first_agent = test_agent("Planner", SwarmAgentRole::Planner);
        let first_conversation_id = first_agent.conversation_id;
        let second_agent = test_agent("Reviewer", SwarmAgentRole::Reviewer);
        let second_conversation_id = second_agent.conversation_id;

        let first_swarm_id = coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.start_swarm("first task".to_string(), vec![first_agent], ctx)
        });
        let second_swarm_id = coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.start_swarm("second task".to_string(), vec![second_agent], ctx)
        });

        assert!(coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.update_agent_status_for_conversation(
                first_conversation_id,
                SwarmAgentStatus::Completed,
                ctx,
            )
        }));
        assert!(coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.update_agent_status_for_conversation(
                second_conversation_id,
                SwarmAgentStatus::BlockedOnUser,
                ctx,
            )
        }));
        assert!(!coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.update_agent_status_for_conversation(
                AIConversationId::new(),
                SwarmAgentStatus::Thinking,
                ctx,
            )
        }));

        coordinator.read(&app, |coordinator, _| {
            assert_eq!(
                coordinator.swarm(first_swarm_id).unwrap().agents[0].status,
                SwarmAgentStatus::Completed
            );
            assert_eq!(
                coordinator.swarm(second_swarm_id).unwrap().agents[0].status,
                SwarmAgentStatus::BlockedOnUser
            );
            assert_eq!(coordinator.current_swarm_id(), Some(second_swarm_id));
        });
    });
}

#[test]
fn status_updates_ignore_reused_terminal_with_different_conversation() {
    App::test((), |mut app| async move {
        let coordinator = app.add_model(|_| SwarmCoordinator::new());
        let terminal_view_id = EntityId::new();
        let swarm_conversation_id = AIConversationId::new();
        let later_conversation_id = AIConversationId::new();
        let agent = SwarmAgent::new(
            terminal_view_id,
            swarm_conversation_id,
            "Planner",
            SwarmAgentRole::Planner,
            SwarmAgentStatus::Idle,
        );

        let swarm_id = coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.start_swarm("task".to_string(), vec![agent], ctx)
        });

        assert!(!coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.update_agent_status_for_conversation(
                later_conversation_id,
                SwarmAgentStatus::Completed,
                ctx,
            )
        }));

        coordinator.read(&app, |coordinator, _| {
            let agent = &coordinator.swarm(swarm_id).unwrap().agents[0];
            assert_eq!(agent.terminal_view_id, terminal_view_id);
            assert_eq!(agent.conversation_id, swarm_conversation_id);
            assert_eq!(agent.status, SwarmAgentStatus::Idle);
        });
    });
}

#[test]
fn current_swarm_controls_are_noops_without_active_swarm() {
    App::test((), |mut app| async move {
        let coordinator = app.add_model(|_| SwarmCoordinator::new());

        assert!(!coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.pause_current_swarm(ctx)
        }));
        assert!(!coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.resume_current_swarm(ctx)
        }));
        assert!(!coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.end_current_swarm(ctx)
        }));

        coordinator.read(&app, |coordinator, _| {
            assert!(coordinator.current_swarm().is_none());
            assert!(!coordinator.has_active_swarms());
        });
    });
}

#[test]
fn update_agent_status_reports_whether_it_changed_state() {
    App::test((), |mut app| async move {
        let coordinator = app.add_model(|_| SwarmCoordinator::new());
        let agent = test_agent("Planner", SwarmAgentRole::Planner);
        let conversation_id = agent.conversation_id;

        let swarm_id = coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.start_swarm("task".to_string(), vec![agent], ctx)
        });

        assert!(coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.update_agent_status(
                swarm_id,
                conversation_id,
                SwarmAgentStatus::Thinking,
                ctx,
            )
        }));
        assert!(!coordinator.update(&mut app, |coordinator, ctx| {
            coordinator.update_agent_status(
                swarm_id,
                conversation_id,
                SwarmAgentStatus::Thinking,
                ctx,
            )
        }));
        coordinator.read(&app, |coordinator, _| {
            assert_eq!(
                coordinator.swarm(swarm_id).unwrap().agents[0].status,
                SwarmAgentStatus::Thinking
            );
        });
    });
}
