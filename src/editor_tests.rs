use super::*;
use compass::{CompassCandidate, CompassInterval, CompassPerformer, CompassScope};

/// Matches each performer to the spot with the same index, between Sets 1 and 2.
fn compass_preview(
    performers: &[(u32, Point)],
    spots: &[Point],
    route: CompassRoute,
) -> CompassPreview {
    CompassPreview {
        performers: performers
            .iter()
            .map(|(id, point)| CompassPerformer {
                id: *id,
                source: *point,
                original_destination: *point,
            })
            .collect(),
        spots: spots.to_vec(),
        candidates: vec![CompassCandidate::new(
            "Test plan",
            (0..spots.len()).collect(),
            route,
        )],
        selected_candidate: 0,
        destination_set: 1,
        destination_subset: None,
        interval: Some(CompassInterval {
            set_index: 0,
            source_offset: 0.0,
            destination_offset: 8.0,
        }),
        scope: CompassScope::IncomingOnly,
    }
}

#[test]
fn distributes_selected_performers_at_guide_spacing() {
    let mut app = DrillApp::default();
    for x in 0..3 {
        let id = app.show.add_performer(Point::new(x as f32, 5.0));
        app.selected.insert(id);
    }
    app.show.sets[0].guides.push(FormationGuide {
        id: 1,
        spacing_steps: 2.0,
        spot_count: 3,
        fill_guide: false,
        reverse_spots: false,
        kind: GuideKind::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
        },
    });
    app.selected_guide = Some(1);
    app.distribute_selected_on_guide();
    assert!(app.compass_preview.is_some());
    assert!(app.approve_compass_preview());

    let points: Vec<Point> = app.show.sets[0].positions.values().copied().collect();
    assert_eq!(points[0], Point::new(3.0, 0.0));
    assert_eq!(points[1], Point::new(5.0, 0.0));
    assert_eq!(points[2], Point::new(7.0, 0.0));
}

#[test]
fn compass_match_uses_and_updates_the_active_subset() {
    let mut app = DrillApp::default();
    let first = app.show.add_performer(Point::new(0.0, 0.0));
    let second = app.show.add_performer(Point::new(10.0, 0.0));
    app.show.add_set(0);
    app.show.sets[0].subsets = vec![
        Subset {
            id: 1,
            name: "Subset 1".into(),
            offset_count: 2.0,
            positions: BTreeMap::from([
                (first, Point::new(10.0, 2.0)),
                (second, Point::new(0.0, 2.0)),
            ]),
        },
        Subset {
            id: 2,
            name: "Subset 2".into(),
            offset_count: 4.0,
            positions: BTreeMap::from([
                (first, Point::new(5.0, 3.0)),
                (second, Point::new(5.0, 3.0)),
            ]),
        },
    ];
    app.active_subset = Some(2);
    app.playhead = 4.0;
    app.selected = BTreeSet::from([first, second]);
    app.show.sets[0].guides.push(FormationGuide::new(
        1,
        2,
        GuideKind::Line {
            start: Point::new(0.0, 4.0),
            end: Point::new(10.0, 4.0),
        },
    ));
    app.selected_guide = Some(1);

    app.distribute_selected_on_guide();
    let names: Vec<&str> = app
        .compass_preview
        .as_ref()
        .unwrap()
        .candidates
        .iter()
        .map(|candidate| candidate.name.as_str())
        .collect();
    assert!(names.contains(&"Shortest total"));
    assert!(names.contains(&"Avoid collisions"));
    assert!(names.contains(&"Curve left"));
    assert!(names.contains(&"Avoid + curve left"));
    assert!(app.approve_compass_preview());

    assert_eq!(app.show.sets[0].positions[&first], Point::new(0.0, 0.0));
    assert_eq!(
        app.show.sets[0].subsets[0].positions[&first],
        Point::new(10.0, 2.0)
    );
    assert_eq!(
        app.show.sets[0].subsets[1].positions[&first],
        Point::new(10.0, 4.0)
    );
    assert_eq!(
        app.show.sets[0].subsets[1].positions[&second],
        Point::new(0.0, 4.0)
    );
}

#[test]
fn incoming_only_carries_the_spot_assignment_forward() {
    let mut app = DrillApp::default();
    let first = app.show.add_performer(Point::new(0.0, 0.0));
    let second = app.show.add_performer(Point::new(10.0, 0.0));
    app.show.add_set(0);
    app.show.add_set(1);
    app.show.sets[2]
        .positions
        .insert(first, Point::new(2.0, 8.0));
    app.show.sets[2]
        .positions
        .insert(second, Point::new(18.0, 8.0));
    app.compass_preview = Some(compass_preview(
        &[
            (first, Point::new(0.0, 0.0)),
            (second, Point::new(10.0, 0.0)),
        ],
        &[Point::new(10.0, 0.0), Point::new(0.0, 0.0)],
        CompassRoute::Straight,
    ));

    assert!(app.approve_compass_preview());
    assert_eq!(app.show.sets[1].positions[&first], Point::new(10.0, 0.0));
    assert_eq!(app.show.sets[2].positions[&first], Point::new(18.0, 8.0));
    assert_eq!(app.show.sets[2].positions[&second], Point::new(2.0, 8.0));
}

#[test]
fn curved_compass_plan_creates_playable_intermediate_subsets() {
    let mut app = DrillApp::default();
    let performer = app.show.add_performer(Point::new(10.0, 10.0));
    app.show.add_set(0);
    app.compass_preview = Some(compass_preview(
        &[(performer, Point::new(10.0, 10.0))],
        &[Point::new(20.0, 10.0)],
        CompassRoute::Curve(0.22),
    ));

    assert!(app.approve_compass_preview());
    assert_eq!(app.show.sets[0].subsets.len(), 2);
    assert!((app.show.sets[0].subsets[0].offset_count - 8.0 / 3.0).abs() < 0.001);
    assert!(app.show.sets[0].subsets[0].positions[&performer].y > 10.0);
    assert_eq!(
        app.show.sets[1].positions[&performer],
        Point::new(20.0, 10.0)
    );
}

#[test]
fn grid_snapping_defaults_on_and_uses_the_configured_interval() {
    let mut app = DrillApp {
        grid_snap_steps: 0.5,
        ..DrillApp::default()
    };
    assert_eq!(app.snap_point(Point::new(1.24, 2.76)), Point::new(1.0, 3.0));
    app.snap_to_grid = false;
    assert_eq!(
        app.snap_point(Point::new(1.24, 2.76)),
        Point::new(1.24, 2.76)
    );
}

#[test]
fn project_uses_uniform_guide_spots_instead_of_nearest_points() {
    let mut app = DrillApp::default();
    for point in [
        Point::new(12.0, 10.0),
        Point::new(13.0, 10.0),
        Point::new(14.0, 10.0),
        Point::new(15.0, 10.0),
    ] {
        let id = app.show.add_performer(point);
        app.selected.insert(id);
    }
    app.show.sets[0].guides.push(FormationGuide::new(
        1,
        4,
        GuideKind::Circle {
            center: Point::new(10.0, 10.0),
            radius: 5.0,
        },
    ));
    app.selected_guide = Some(1);
    app.project_selected_to_guide();

    let mut positions: Vec<(i32, i32)> = app.show.sets[0]
        .positions
        .values()
        .map(|point| (point.x.round() as i32, point.y.round() as i32))
        .collect();
    positions.sort_unstable();
    assert_eq!(positions, vec![(5, 10), (10, 5), (10, 15), (15, 10)]);
}
