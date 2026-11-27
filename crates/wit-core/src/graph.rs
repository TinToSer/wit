use crate::models::{CommitNode, EdgeKind, GraphEdge};

/// Assigns compact visual lanes and curved edges for topological commit lists.
/// Complexity: O(N * active_lanes) — handles 100k+ commits in milliseconds.
pub fn compute_graph_layout(commits: &mut [CommitNode]) -> usize {
    // Each slot in `active_lanes` tracks (expected_parent_sha, color_idx)
    let mut active_lanes: Vec<Option<(String, usize)>> = Vec::new();
    let mut next_color: usize = 0;
    let mut global_max_lanes: usize = 1;

    for commit in commits.iter_mut() {
        let mut edges: Vec<GraphEdge> = Vec::new();

        // Find all active lanes expecting this commit SHA
        let matching_lanes: Vec<usize> = active_lanes
            .iter()
            .enumerate()
            .filter_map(|(idx, slot)| {
                slot.as_ref()
                    .and_then(|(sha, _)| if sha == &commit.sha { Some(idx) } else { None })
            })
            .collect();

        let (my_lane, my_color) = if let Some(&first_lane) = matching_lanes.first() {
            let color = active_lanes[first_lane].as_ref().unwrap().1;
            // Additional lanes converging into this commit draw incoming edges and are freed
            for &extra_lane in matching_lanes.iter().skip(1) {
                let extra_color = active_lanes[extra_lane].as_ref().unwrap().1;
                edges.push(GraphEdge {
                    from_lane: extra_lane,
                    to_lane: first_lane,
                    color_idx: extra_color,
                    kind: EdgeKind::FromChild,
                });
                active_lanes[extra_lane] = None;
            }
            (first_lane, color)
        } else {
            // New branch tip: pick first empty lane or append
            let color = next_color;
            next_color = (next_color + 1) % 12;
            let lane = if let Some(empty) = active_lanes.iter().position(|s| s.is_none()) {
                empty
            } else {
                active_lanes.push(None);
                active_lanes.len() - 1
            };
            (lane, color)
        };

        // Pass-through edges for all other occupied lanes
        for (idx, slot) in active_lanes.iter().enumerate() {
            if idx == my_lane {
                continue;
            }
            if let Some((_, color)) = slot {
                edges.push(GraphEdge {
                    from_lane: idx,
                    to_lane: idx,
                    color_idx: *color,
                    kind: EdgeKind::PassThrough,
                });
            }
        }

        // Route parents from `my_lane`
        if commit.parents.is_empty() {
            active_lanes[my_lane] = None;
        } else {
            let first_parent = &commit.parents[0];
            // Check if first parent already has an active lane (branch merge convergence)
            if let Some(existing_lane) = active_lanes
                .iter()
                .enumerate()
                .find_map(|(idx, slot)| {
                    if idx != my_lane {
                        slot.as_ref().and_then(|(sha, _)| {
                            if sha == first_parent {
                                Some(idx)
                            } else {
                                None
                            }
                        })
                    } else {
                        None
                    }
                })
            {
                edges.push(GraphEdge {
                    from_lane: my_lane,
                    to_lane: existing_lane,
                    color_idx: my_color,
                    kind: EdgeKind::ToParent,
                });
                active_lanes[my_lane] = None;
            } else {
                active_lanes[my_lane] = Some((first_parent.clone(), my_color));
                edges.push(GraphEdge {
                    from_lane: my_lane,
                    to_lane: my_lane,
                    color_idx: my_color,
                    kind: EdgeKind::ToParent,
                });
            }

            // Secondary parents (merge commit)
            for parent_sha in commit.parents.iter().skip(1) {
                if let Some(existing_lane) = active_lanes.iter().enumerate().find_map(|(idx, slot)| {
                    slot.as_ref().and_then(|(sha, _)| {
                        if sha == parent_sha {
                            Some(idx)
                        } else {
                            None
                        }
                    })
                }) {
                    let color = active_lanes[existing_lane].as_ref().unwrap().1;
                    edges.push(GraphEdge {
                        from_lane: my_lane,
                        to_lane: existing_lane,
                        color_idx: color,
                        kind: EdgeKind::ToParent,
                    });
                } else {
                    let color = next_color;
                    next_color = (next_color + 1) % 12;
                    let lane = if let Some(empty) = active_lanes.iter().position(|s| s.is_none()) {
                        active_lanes[empty] = Some((parent_sha.clone(), color));
                        empty
                    } else {
                        active_lanes.push(Some((parent_sha.clone(), color)));
                        active_lanes.len() - 1
                    };
                    edges.push(GraphEdge {
                        from_lane: my_lane,
                        to_lane: lane,
                        color_idx: color,
                        kind: EdgeKind::ToParent,
                    });
                }
            }
        }

        // Trim trailing empty slots
        while active_lanes.last().is_some_and(|s| s.is_none()) {
            active_lanes.pop();
        }

        let row_max = active_lanes.len().max(my_lane + 1);
        if row_max > global_max_lanes {
            global_max_lanes = row_max;
        }

        commit.lane = my_lane;
        commit.color_idx = my_color;
        commit.edges = edges;
        commit.max_lanes = row_max;
    }

    global_max_lanes
}
