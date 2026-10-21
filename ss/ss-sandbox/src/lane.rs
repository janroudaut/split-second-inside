//! The AI track of a subtrack as `ss_ai::lane::Lane` (docs/44 section 3).
use ss_ai::lane::{Lane, Link, Node, Section};
use ss_level::track::Lip;

pub fn lane_from_lip(lip: &Lip) -> Lane {
    Lane {
        nodes: lip.nodes.iter().map(|n| Node { quat: n.quat, pos: n.position, width: n.width, frac: Some(n.extra.racing_fraction()), extra0: n.extra.words[0], flags: n.extra.words[10].to_le_bytes(), respot_speed: f32::from_bits(n.extra.words[9]), ai_respot_mph: f32::from_bits(n.extra.words[1]), first_in: n.in_links.first().map(|&x| x as usize), first_out: n.out_links.first().map(|&x| x as usize) }).collect(),
        links: lip
            .links
            .iter()
            .map(|l| Link {
                start: l.start_node as usize,
                end: l.end_node as usize,
                start_plane: l.start_plane,
                end_plane: l.end_plane,
                left_plane: l.left_plane,
                right_plane: l.right_plane,
                lengths: l.lengths,
                section: l.section as usize,
                prev: l.prev_links.iter().map(|&x| x as usize).collect(),
                next: l.next_links.iter().map(|&x| x as usize).collect(),
                distance: l.distance,
                quat: l.quat,
                bbox: [[l.points[0][0], l.points[0][1], l.points[0][2]], [l.points[1][0], l.points[1][1], l.points[1][2]]],
            })
            .collect(),
        sections: lip
            .sections
            .iter()
            .map(|s| Section {
                first: s.first_link as usize,
                last: s.last_link as usize,
                length: s.length,
                prev: s.prev_sections.iter().map(|&x| x as usize).collect(),
                next: s.next_sections.iter().map(|&x| x as usize).collect(),
                extra: s.extra,
            })
            .collect(),
    }
}
