//! Finite groups: Cayley graphs, multiplication tables, subgroup lattices; and tables of ℤ/n.

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};
use theorize_math::groups::{CosetSide, Cosets, FiniteGroup, LayoutKind, Subgroup};
use theorize_native::Value;

use super::{Ctx, Out, facts_text};
use crate::RenderError;
use crate::canvas::{Canvas, LegendMark, Rgb, pal};
use crate::fmt::plural;

const GEN_NAMES: [&str; 8] = [
    "gold", "teal", "pink", "lime", "lavender", "orange", "blue", "salmon",
];
const CHALK: Rgb = Rgb(236, 232, 223, 1.0);

/// The group, the subgroup (for subgroup views) and the selected element.
struct Target<'a> {
    g: &'a FiniteGroup,
    h: Option<&'a Subgroup>,
    sel: Option<usize>,
}

fn target<'a>(cx: &'a Ctx) -> Result<Target<'a>, RenderError> {
    let (g, h, mut sel) = match cx.value {
        Value::Group(g) => (&**g, None, None),
        Value::Subgroup(g, h) => (&**g, Some(&**h), None),
        Value::Elem(g, x) => (&**g, None, Some(*x)),
        _ => return Err(RenderError::Eval("not a group".into())),
    };
    if let Some(s) = cx.state.get("selection") {
        let pick = s
            .as_str()
            .or_else(|| s.get("element").and_then(Json::as_str))
            .and_then(|t| g.element(t))
            .or_else(|| s.as_u64().map(|k| k as usize).filter(|k| *k < g.order()));
        if pick.is_some() {
            sel = pick;
        }
    }
    Ok(Target { g, h, sel })
}

fn side(cx: &Ctx) -> CosetSide {
    if cx.str(&["side"]) == Some("right") {
        CosetSide::Right
    } else {
        CosetSide::Left
    }
}

/// v1's element colours: the identity chalk, the rest round the hue circle from 210°.
fn elem_colours(g: &FiniteGroup) -> Vec<Rgb> {
    let n = g.order();
    let mut out = Vec::with_capacity(n);
    let mut r = 0usize;
    for i in 0..n {
        if i == g.identity() {
            out.push(CHALK);
            continue;
        }
        let l = if n > 16 && r % 2 == 1 { 0.5 } else { 0.62 };
        out.push(Rgb::hsl(
            210.0 + 360.0 * r as f64 / (n.max(2) - 1) as f64,
            0.5,
            l,
        ));
        r += 1;
    }
    out
}

/// v1's coset colours (`t` darkens within a coset).
fn coset_colour(c: usize, k: usize, t: f64) -> Rgb {
    if c == 0 {
        return Rgb::hsl(42.0, 0.14, 0.88 - 0.16 * t);
    }
    Rgb::hsl(
        205.0 + 360.0 * (c - 1) as f64 / (k.max(2) - 1) as f64,
        0.52,
        0.66 - 0.16 * t,
    )
}

fn set_str(g: &FiniteGroup, els: &[usize], cap: usize) -> String {
    let mut parts: Vec<&str> = els.iter().take(cap).map(|&x| g.label(x)).collect();
    if els.len() > cap {
        parts.push("…");
    }
    format!("{{{}}}", parts.join(", "))
}

/// Facts shared by all group views.
fn group_lines(t: &Target, cx: &Ctx, gens: &[usize]) -> (Vec<String>, Json) {
    let g = t.g;
    let f = g.facts();
    let mut lines = Vec::new();
    let id = if f.identification.certain {
        format!("≅ {}", f.identification.name)
    } else {
        format!("identification uncertain: {}", f.identification.name)
    };
    lines.push(format!(
        "Group {} = {}: order {}, {id}, {}{}.",
        cx.name_of_group(),
        g.name(),
        f.order,
        if f.abelian { "abelian" } else { "non-abelian" },
        if f.solvable {
            ", solvable"
        } else {
            ", not solvable"
        }
    ));
    lines.push(format!(
        "Generators: {}.",
        gens.iter()
            .enumerate()
            .map(|(k, &s)| format!(
                "{} (order {}, {})",
                g.label(s),
                g.element_order(s),
                GEN_NAMES[k % 8]
            ))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    lines.push(format!(
        "Class equation {} ({} conjugacy classes); centre of order {}; derived subgroup of order {}; exponent {}.",
        f.class_equation, f.class_count, f.centre_order, f.derived_order, f.exponent
    ));
    lines.push(format!(
        "Element orders: {}.",
        f.element_orders
            .iter()
            .map(|(o, c)| format!("{c} of order {o}"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    lines.push(format!(
        "Subgroups: {}{} ({} normal).",
        f.subgroup_count,
        if f.lattice_complete {
            ""
        } else {
            " found (search capped)"
        },
        f.normal_subgroup_count
    ));
    let mut data = json!({
        "group": g.name(),
        "order": f.order,
        "identification": f.identification.name,
        "certain": f.identification.certain,
        "abelian": f.abelian,
        "generators": gens.iter().map(|&s| g.label(s)).collect::<Vec<_>>(),
        "classEquation": f.class_equation,
        "classCount": f.class_count,
        "centreOrder": f.centre_order,
        "subgroupCount": f.subgroup_count,
        "normalSubgroupCount": f.normal_subgroup_count,
    });
    if let Some(h) = t.h {
        let hid = g.identify_subgroup(h);
        let normal = g.is_normal(h);
        let cos = g.cosets(h, side(cx));
        lines.push(format!(
            "Subgroup {} = {} ≅ {}: order {}, index {}, {}.",
            cx.name,
            g.subgroup_name(h),
            hid.name,
            h.order(),
            g.index(h),
            if normal { "normal" } else { "not normal" }
        ));
        lines.push(format!(
            "Elements of {}: {}.",
            cx.name,
            set_str(g, h.elements(), 48)
        ));
        let word = if side(cx) == CosetSide::Left {
            format!("Left cosets g{}", cx.name)
        } else {
            format!("Right cosets {}g", cx.name)
        };
        let shown: Vec<String> = cos
            .members
            .iter()
            .zip(&cos.reps)
            .take(24)
            .map(|(m, &r)| {
                format!(
                    "{}: {}",
                    coset_name(g, cx.name, r, side(cx)),
                    set_str(g, m, 12)
                )
            })
            .collect();
        lines.push(format!(
            "{word} ({}): {}{}.",
            cos.reps.len(),
            shown.join("; "),
            if cos.reps.len() > 24 { "; …" } else { "" }
        ));
        if normal && let Ok(q) = g.identify_quotient(h) {
            lines.push(format!("Quotient G/{} ≅ {}.", cx.name, q.name));
            data["quotient"] = json!(q.name);
        }
        data["subgroup"] = json!({
            "name": g.subgroup_name(h),
            "order": h.order(),
            "index": g.index(h),
            "normal": normal,
            "identification": hid.name,
            "elements": h.elements().iter().map(|&x| g.label(x)).collect::<Vec<_>>(),
            "cosets": cos.members.iter().map(|m| m.iter().map(|&x| g.label(x)).collect::<Vec<_>>()).collect::<Vec<_>>(),
        });
    }
    if let Some(x) = t.sel {
        let cyc = g.subgroup(&[x]);
        lines.push(format!(
            "Selected element {}: order {}, conjugacy class of size {} {}, ⟨{}⟩ = {}.",
            g.label(x),
            g.element_order(x),
            g.conjugacy_class(x).len(),
            set_str(g, &g.conjugacy_class(x), 12),
            g.label(x),
            set_str(g, cyc.elements(), 24)
        ));
        data["selection"] = json!({
            "element": g.label(x),
            "order": g.element_order(x),
            "classSize": g.conjugacy_class(x).len(),
        });
    }
    (lines, data)
}

fn coset_name(g: &FiniteGroup, h: &str, rep: usize, side: CosetSide) -> String {
    if rep == g.identity() {
        return h.into();
    }
    match side {
        CosetSide::Left => format!("{}{h}", g.label(rep)),
        CosetSide::Right => format!("{h}{}", g.label(rep)),
    }
}

impl Ctx<'_> {
    fn name_of_group(&self) -> String {
        match self.value {
            Value::Group(_) => self.name.to_owned(),
            _ => "G".to_owned(),
        }
    }
}

fn generators(cx: &Ctx, g: &FiniteGroup) -> Vec<usize> {
    let from_state: Vec<usize> = cx
        .state
        .get("generators")
        .and_then(Json::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().and_then(|s| g.element(s)))
                .collect()
        })
        .unwrap_or_default();
    if from_state.is_empty() {
        g.generators().to_vec()
    } else {
        from_state
    }
}

pub fn cayley(cx: &Ctx) -> Result<Out, RenderError> {
    let t = target(cx)?;
    let g = t.g;
    let n = g.order();
    let gens = generators(cx, g);
    let graph = g.cayley_graph(&gens);
    let gens = graph.generators.clone();
    let (mut lines, mut data) = group_lines(&t, cx, &gens);
    let cos: Option<Cosets> = t.h.map(|h| g.cosets(h, side(cx)));
    lines.insert(
        0,
        format!(
            "Cayley graph of {} (order {n}, identified as {}) for {}: {} vertices, {} edges, {} (Symmetric layout).",
            g.name(),
            g.identify().name,
            if gens.is_empty() {
                "no generators".to_owned()
            } else {
                gens.iter()
                    .map(|&s| g.label(s).to_owned())
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            n,
            graph.edges.len(),
            if graph.components == 1 {
                "connected".to_owned()
            } else {
                format!(
                    "{} components (the generators span a subgroup of index {})",
                    graph.components, graph.components
                )
            }
        ),
    );
    let mut drawn = "Drawn: vertices are elements (identity at the top of the main ring for ring layouts), a directed edge x → x·s for each generator s in its colour (arrows; involutions as plain lines)".to_owned();
    if t.h.is_some() {
        drawn.push_str(", vertices coloured by coset (the subgroup itself is the pale one) and its elements ringed in white");
    }
    if t.sel.is_some() {
        drawn.push_str(", the selected element ringed in sky blue and ⟨x⟩ in thin sky blue");
    }
    drawn.push('.');
    lines.push(drawn);
    data["edges"] = json!(graph.edges.len());
    data["components"] = json!(graph.components);

    let canvas = cx.canvas().map(|mut c| {
        let pos = g.cayley_layout(LayoutKind::Symmetric, &gens, 2);
        let fr = cx.frame(cx.region_equal([-1.18, -1.18, 1.18, 1.18]));
        let top_pad = 14.0 * c.ts;
        let scale = |p: [f64; 3]| {
            let (x, y) = fr.s([p[0], p[1]]);
            // keep clear of the title band
            (x, top_pad + y * (1.0 - top_pad / cx.h as f32))
        };
        let xy: Vec<(f32, f32)> = pos.iter().map(|p| scale(*p)).collect();
        // node radius from nearest-neighbour spacing
        let mut nn: Vec<f32> = (0..n)
            .map(|i| {
                (0..n)
                    .filter(|&j| j != i)
                    .map(|j| (xy[i].0 - xy[j].0).hypot(xy[i].1 - xy[j].1))
                    .fold(f32::INFINITY, f32::min)
            })
            .collect();
        nn.sort_by(f32::total_cmp);
        let typ = if n > 1 { nn[n / 4] } else { 60.0 };
        let rad = (typ * 0.3).clamp(2.5, 9.0 * c.ts);
        let asz = (rad * 0.8).clamp(4.5, 12.0);
        let gidx: BTreeMap<usize, usize> = gens.iter().enumerate().map(|(k, &s)| (s, k)).collect();
        for e in &graph.edges {
            let k = gidx.get(&e.generator).copied().unwrap_or(e.generator_index);
            let col = pal::SERIES[k % 8];
            let (a, b) = (xy[e.from], xy[e.to]);
            c.line(a, b, col.alpha(0.9), if n > 80 { 1.3 } else { 2.4 });
            if !e.involution {
                let d = (b.0 - a.0, b.1 - a.1);
                let l = d.0.hypot(d.1);
                if l > asz * 2.2 {
                    let tip = (a.0 + d.0 * 0.58, a.1 + d.1 * 0.58);
                    c.arrowhead(tip, d, asz, col);
                }
            }
        }
        let cyc = t.sel.map(|x| g.subgroup(&[x]));
        for i in 0..n {
            let (x, y) = xy[i];
            let fill = match &cos {
                Some(cs) => {
                    let pos_in = cs.members[cs.coset_of[i]]
                        .iter()
                        .position(|&m| m == i)
                        .unwrap_or(0);
                    let k = cs.reps.len();
                    let hn = cs.members[0].len();
                    coset_colour(
                        cs.coset_of[i],
                        k,
                        if hn > 1 {
                            pos_in as f64 / (hn - 1) as f64
                        } else {
                            0.5
                        },
                    )
                }
                None => Rgb::hex(0xcfcabf),
            };
            if let Some(h) = t.h
                && h.contains(i)
            {
                c.circle(x, y, rad + 3.5, None, Some((CHALK, 2.0)));
            }
            if let Some(cy) = &cyc
                && cy.contains(i)
                && Some(i) != t.sel
            {
                c.circle(x, y, rad + 3.5, None, Some((pal::ACCENT, 1.6)));
            }
            c.circle(x, y, rad, Some(fill), Some((Rgb::hex(0x050506), 1.2)));
            if Some(i) == t.sel {
                c.circle(x, y, rad + 4.5, None, Some((pal::ACCENT, 3.2)));
            }
        }
        // labels when there is room
        let labels: Vec<&str> = (0..n).map(|i| g.label(i)).collect();
        let wmed = {
            let mut w: Vec<f32> = labels.iter().map(|s| c.text_width(s)).collect();
            w.sort_by(f32::total_cmp);
            w.get(n / 2).copied().unwrap_or(0.0)
        };
        if typ >= 26.0 && wmed < typ * 1.1 {
            // each label outside its node, pointing away from the centroid of the layout
            let (mx, my) = (
                xy.iter().map(|p| p.0).sum::<f32>() / n as f32,
                xy.iter().map(|p| p.1).sum::<f32>() / n as f32,
            );
            let th = c.text_height();
            for i in 0..n {
                let (x, y) = xy[i];
                let w = c.text_width(labels[i]);
                let (mut ux, mut uy) = (x - mx, y - my);
                let m = ux.hypot(uy);
                if m < 1.0 {
                    (ux, uy) = (0.0, -1.0);
                } else {
                    (ux, uy) = (ux / m, uy / m);
                }
                let off = rad + 8.0 + 0.5 * (ux.abs() * w + uy.abs() * th);
                let (lx, ly) = (x + ux * off, y + uy * off);
                c.label(lx - w / 2.0, ly - th / 2.0, labels[i], pal::INK);
            }
        } else if let Some(x) = t.sel {
            let (px, py) = xy[x];
            let w = c.text_width(labels[x]);
            c.label(
                px - w / 2.0,
                py - rad - c.text_height() - 7.0,
                labels[x],
                pal::ACCENT,
            );
        }
        c.title(&format!(
            "Cayley graph of {} (order {n})",
            match cx.value {
                Value::Subgroup(..) => format!(
                    "{} with {} = {}",
                    g.name(),
                    cx.name,
                    t.h.map(|h| g.subgroup_name(h)).unwrap_or_default()
                ),
                _ => g.name().to_owned(),
            }
        ));
        let gl: Vec<String> = gens
            .iter()
            .map(|&s| format!("x → x{}", g.label(s)))
            .collect();
        let in_h = format!("in {}", cx.name);
        let mut legend: Vec<(LegendMark, &str)> = gl
            .iter()
            .enumerate()
            .map(|(k, s)| (LegendMark::Line(pal::SERIES[k % 8], 3.0), s.as_str()))
            .collect();
        if t.h.is_some() {
            legend.push((LegendMark::Hollow(CHALK), in_h.as_str()));
        }
        c.legend(&legend);
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: None,
    })
}

pub fn table(cx: &Ctx) -> Result<Out, RenderError> {
    if let Value::Zmod(z) = cx.value {
        return zmod_table(cx, z.modulus());
    }
    let t = target(cx)?;
    let g = t.g;
    let n = g.order();
    let gens = generators(cx, g);
    let (mut lines, data) = group_lines(&t, cx, &gens);
    let cos = t.h.map(|h| g.cosets(h, side(cx)));
    let order: Vec<usize> = match &cos {
        Some(cs) => cs.order.clone(),
        None => (0..n).collect(),
    };
    let tbl = g.table();
    let abelian = (0..n).all(|i| (0..n).all(|j| tbl[i][j] == tbl[j][i]));
    let op = if g.is_additive() { "+" } else { "·" };
    let mut head = format!(
        "Multiplication table of {} ({n}×{n}): the cell in row a, column b is a{op}b; {}; every element appears exactly once in each row and column (a Latin square).",
        g.name(),
        if abelian {
            "symmetric about the diagonal (abelian)"
        } else {
            "not symmetric (non-abelian)"
        }
    );
    if let (Some(cs), Some(h)) = (&cos, t.h) {
        // are the coset blocks uniform?
        let k = cs.reps.len();
        let hn = h.order();
        let mut uniform = true;
        for bi in 0..k {
            for bj in 0..k {
                let first = cs.coset_of[tbl[cs.order[bi * hn]][cs.order[bj * hn]]];
                for i in 0..hn {
                    for j in 0..hn {
                        let v = tbl[cs.order[bi * hn + i]][cs.order[bj * hn + j]];
                        uniform &= cs.coset_of[v] == first;
                    }
                }
            }
        }
        head.push_str(&format!(
            " Rows and columns are grouped by the {} {} cosets of {} (blocks of {hn}), and cells are coloured by the coset of the product: {}",
            k,
            if side(cx) == CosetSide::Left { "left" } else { "right" },
            cx.name,
            if uniform {
                "every block is a single colour, so coset multiplication is well defined (the subgroup is normal) and the block pattern is the table of the quotient."
            } else {
                "some blocks mix colours, so coset multiplication is not well defined (the subgroup is not normal)."
            }
        ));
    } else {
        head.push_str(" Cells are coloured by element (the identity is chalk white).");
    }
    lines.insert(0, head);
    lines.push(format!(
        "Row/column order: {}.",
        order
            .iter()
            .take(64)
            .map(|&x| g.label(x))
            .collect::<Vec<_>>()
            .join(", ")
            + if n > 64 { ", …" } else { "" }
    ));

    let canvas = cx.canvas().map(|mut c| {
        let cols: Vec<Rgb> = match &cos {
            Some(cs) => {
                let k = cs.reps.len();
                let hn = cs.members[0].len();
                (0..n)
                    .map(|p| {
                        let pos = cs.members[cs.coset_of[p]]
                            .iter()
                            .position(|&m| m == p)
                            .unwrap_or(0);
                        coset_colour(
                            cs.coset_of[p],
                            k,
                            if hn > 1 {
                                pos as f64 / (hn - 1) as f64
                            } else {
                                0.5
                            },
                        )
                    })
                    .collect()
            }
            None => elem_colours(g),
        };
        let labels: Vec<&str> = (0..n).map(|i| g.label(i)).collect();
        draw_table(
            &mut c,
            n,
            &|i, j| tbl[order[i]][order[j]],
            &order,
            &cols,
            &labels,
            op,
            t.h.map(|h| h.order()).filter(|&hn| hn > 1 && hn < n),
            t.sel.and_then(|x| order.iter().position(|&o| o == x)),
        );
        c.title(&format!("Multiplication table of {}", g.name()));
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: None,
    })
}

#[allow(clippy::too_many_arguments)]
fn draw_table(
    c: &mut Canvas,
    n: usize,
    cell_of: &dyn Fn(usize, usize) -> usize,
    order: &[usize],
    cols: &[Rgb],
    labels: &[&str],
    op: &str,
    block: Option<usize>,
    sel_row: Option<usize>,
) {
    let ts = c.ts;
    let top = 22.0 * ts;
    let pad = 10.0 * ts;
    let avail = (c.w as f32 - 2.0 * pad)
        .min(c.h as f32 - top - pad)
        .max(40.0);
    let mut cell = avail / (n + 1) as f32;
    let mut hdr = cell;
    let lab_ok = cell >= 15.0;
    if !lab_ok {
        hdr = (avail * 0.04).clamp(6.0, 12.0);
        cell = (avail - hdr - 2.0) / n as f32;
    }
    let side = hdr + 2.0 + n as f32 * cell;
    let x0 = (c.w as f32 - side) / 2.0 + hdr + 2.0;
    let y0 = top + hdr + 2.0 + ((c.h as f32 - top - pad - side) / 2.0).max(0.0) * 0.5;
    for i in 0..n {
        for j in 0..n {
            let v = cell_of(i, j);
            c.rect(
                x0 + j as f32 * cell,
                y0 + i as f32 * cell,
                cell + 0.5,
                cell + 0.5,
                cols[v],
            );
        }
    }
    for k in 0..n {
        let col = cols[order[k]];
        c.rect(x0 + k as f32 * cell, y0 - hdr - 2.0, cell, hdr, col);
        c.rect(x0 - hdr - 2.0, y0 + k as f32 * cell, hdr, cell, col);
    }
    if cell >= 6.0 {
        for k in 0..=n {
            let x = x0 + k as f32 * cell;
            let y = y0 + k as f32 * cell;
            c.line(
                (x, y0 - hdr - 2.0),
                (x, y0 + n as f32 * cell),
                Rgb(5, 5, 6, 0.3),
                1.0,
            );
            c.line(
                (x0 - hdr - 2.0, y),
                (x0 + n as f32 * cell, y),
                Rgb(5, 5, 6, 0.3),
                1.0,
            );
        }
    }
    if lab_ok {
        let fits =
            labels.iter().all(|s| c.text_width(s) < cell - 4.0) && c.text_height() < cell - 3.0;
        if fits {
            let ink = Rgb::hex(0x101114);
            for i in 0..n {
                for j in 0..n {
                    let v = cell_of(i, j);
                    c.text_centred(
                        x0 + (j as f32 + 0.5) * cell,
                        y0 + (i as f32 + 0.5) * cell,
                        labels[v],
                        ink,
                    );
                }
            }
            for k in 0..n {
                let s = labels[order[k]];
                c.text_centred(x0 + (k as f32 + 0.5) * cell, y0 - hdr / 2.0 - 2.0, s, ink);
                c.text_centred(x0 - hdr / 2.0 - 2.0, y0 + (k as f32 + 0.5) * cell, s, ink);
            }
            c.text_centred(x0 - hdr / 2.0 - 2.0, y0 - hdr / 2.0 - 2.0, op, pal::INK);
        }
    }
    if let Some(hn) = block
        && hn as f32 * cell >= 7.0
    {
        let w = (cell * 0.24).clamp(1.5, 5.0);
        let mut k = hn;
        while k < n {
            let x = x0 + k as f32 * cell;
            let y = y0 + k as f32 * cell;
            c.line(
                (x, y0 - hdr - 2.0),
                (x, y0 + n as f32 * cell),
                Rgb(5, 5, 6, 1.0),
                w,
            );
            c.line(
                (x0 - hdr - 2.0, y),
                (x0 + n as f32 * cell, y),
                Rgb(5, 5, 6, 1.0),
                w,
            );
            k += hn;
        }
    }
    if let Some(r) = sel_row {
        let lw = (cell * 0.2).clamp(1.5, 3.0);
        c.stroke_rect(
            x0 - hdr - 2.0,
            y0 + r as f32 * cell,
            n as f32 * cell + hdr + 2.0,
            cell,
            pal::ACCENT,
            lw,
        );
        c.stroke_rect(
            x0 + r as f32 * cell,
            y0 - hdr - 2.0,
            cell,
            n as f32 * cell + hdr + 2.0,
            pal::UNSTABLE,
            lw,
        );
    }
}

fn zmod_table(cx: &Ctx, m: u64) -> Result<Out, RenderError> {
    if m == 0 || m > 512 {
        return Err(RenderError::Eval(format!(
            "the table of ℤ/{m} is too big to draw (at most 512)"
        )));
    }
    let n = m as usize;
    let add = cx.str(&["op"]) == Some("add");
    let gcd = |mut a: u64, mut b: u64| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let units: Vec<u64> = (0..m).filter(|&a| gcd(a, m) == 1).collect();
    let zd: Vec<u64> = (1..m).filter(|&a| gcd(a, m) != 1).collect();
    let op = if add { "+" } else { "·" };
    let mut lines = vec![format!(
        "{} table of ℤ/{m} ({n}×{n}): the cell in row a, column b is a {op} b mod {m}; cells coloured by value (0 is dark).",
        if add { "Addition" } else { "Multiplication" }
    )];
    lines.push(format!(
        "{}: {} ({}); {}.",
        plural(units.len(), "unit"),
        units
            .iter()
            .take(48)
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", "),
        if units.len() as u64 == m - 1 && m > 1 {
            "every non-zero element: ℤ/m is a field"
        } else {
            "rows of units are permutations"
        },
        if zd.is_empty() {
            "no zero divisors".to_owned()
        } else {
            format!(
                "zero divisors: {}",
                zd.iter()
                    .take(48)
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    ));
    let data = json!({
        "modulus": m,
        "op": if add { "add" } else { "mul" },
        "units": units,
        "zeroDivisors": zd,
    });
    let canvas = cx.canvas().map(|mut c| {
        let mut cols = vec![pal::PANEL2; n];
        for (v, col) in cols.iter_mut().enumerate().skip(1) {
            *col = Rgb::hsl(
                210.0 + 330.0 * (v - 1) as f64 / (n.max(2) - 1) as f64,
                0.5,
                0.62,
            );
        }
        let labs: Vec<String> = (0..n).map(|v| v.to_string()).collect();
        let labels: Vec<&str> = labs.iter().map(String::as_str).collect();
        let order: Vec<usize> = (0..n).collect();
        let f = |i: usize, j: usize| {
            if add {
                (i + j) % n
            } else {
                ((i as u64 * j as u64) % m) as usize
            }
        };
        draw_table(&mut c, n, &f, &order, &cols, &labels, op, None, None);
        c.title(&format!(
            "{} table of Z/{m}",
            if add { "Addition" } else { "Multiplication" }
        ));
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: None,
    })
}

pub fn lattice(cx: &Ctx) -> Result<Out, RenderError> {
    let t = target(cx)?;
    let g = t.g;
    let gens = generators(cx, g);
    let (mut lines, mut data) = group_lines(&t, cx, &gens);
    let by_class = cx.bool(&["byClass"], false);
    let lat = g.subgroups();
    let lay = g.lattice_layout(&lat, by_class);
    let mut by_order: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, s) in lat.subgroups.iter().enumerate() {
        by_order.entry(s.order).or_default().push(k);
    }
    let here = t.h.and_then(|h| lat.find(h));
    let mut head = format!(
        "Subgroup lattice of {} (Hasse diagram, order increasing upwards): {}{} in {} conjugacy classes, {} normal; {} Hasse edges.",
        g.name(),
        plural(lat.len(), "subgroup"),
        if lat.complete {
            ""
        } else {
            " found (search capped)"
        },
        lat.classes.len(),
        lat.normal().len(),
        lat.hasse_edges().len()
    );
    if by_class {
        head.push_str(" One node per conjugacy class of subgroups.");
    }
    lines.insert(0, head);
    for (o, ks) in by_order.iter().rev() {
        let items: Vec<String> = ks
            .iter()
            .take(16)
            .map(|&k| {
                let s = &lat.subgroups[k];
                format!(
                    "{} ≅ {}{}",
                    s.name,
                    s.identification.name,
                    if s.normal { " (normal)" } else { "" }
                )
            })
            .collect();
        lines.push(format!(
            "- order {o}: {} — {}{}",
            ks.len(),
            items.join(", "),
            if ks.len() > 16 { ", …" } else { "" }
        ));
    }
    let f = g.facts();
    if !f.lagrange_missing.is_empty() {
        lines.push(format!(
            "No subgroup of order {} although it divides |G| (Lagrange's converse fails).",
            f.lagrange_missing
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    lines.push("Drawn: one node per subgroup in rows by order (trivial at the bottom, G at the top), edges for maximal inclusions; normal subgroups filled green, others hollow; the subgroup being viewed ringed in sky blue.".into());
    data["lattice"] = json!({
        "count": lat.len(),
        "complete": lat.complete,
        "classes": lat.classes.len(),
        "normal": lat.normal().len(),
        "byOrder": by_order.iter().map(|(o, ks)| json!({"order": o, "count": ks.len()})).collect::<Vec<_>>(),
    });

    let canvas = cx.canvas().map(|mut c| {
        let (mut x0, mut x1, mut y0, mut y1) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for nd in &lay.nodes {
            x0 = x0.min(nd.x);
            x1 = x1.max(nd.x);
            y0 = y0.min(nd.y);
            y1 = y1.max(nd.y);
        }
        if !x0.is_finite() {
            return c;
        }
        let ts = c.ts;
        let (left, right, top, bot) = (
            40.0 * ts as f64,
            20.0 * ts as f64,
            30.0 * ts as f64,
            34.0 * ts as f64,
        );
        let (pw, ph) = (cx.w as f64 - left - right, cx.h as f64 - top - bot);
        let sx = |x: f64| {
            if x1 - x0 < 1e-9 {
                (left + pw / 2.0) as f32
            } else {
                (left + (x - x0) / (x1 - x0) * pw) as f32
            }
        };
        let sy = |y: f64| {
            if y1 - y0 < 1e-9 {
                (top + ph / 2.0) as f32
            } else {
                (top + (y1 - y) / (y1 - y0) * ph) as f32
            }
        };
        // row labels (orders) on the left
        for row in &lay.rows {
            let y = sy(row.y);
            c.line(
                (left as f32 - 6.0, y),
                (cx.w as f32 - right as f32 / 2.0, y),
                pal::GRID.alpha(0.4),
                1.0,
            );
            let s = row.order.to_string();
            c.text(6.0 * ts, y - c.text_height() / 2.0, &s, pal::MUTED);
        }
        for e in &lay.edges {
            let (a, b) = (&lay.nodes[e.lower], &lay.nodes[e.upper]);
            c.line(
                (sx(a.x), sy(a.y)),
                (sx(b.x), sy(b.y)),
                pal::MUTED.alpha(0.55),
                1.4,
            );
        }
        let n_nodes = lay.nodes.len();
        let r = (9.0 * ts).min((pw as f32 / (n_nodes as f32).sqrt() / 4.0).max(3.0));
        for nd in lay.nodes.iter() {
            let (x, y) = (sx(nd.x), sy(nd.y));
            if nd.normal {
                c.circle(x, y, r, Some(pal::STABLE), Some((pal::BG, 1.5)));
            } else {
                c.circle(x, y, r, Some(pal::BG), Some((pal::MUTED, 2.0)));
            }
            if here.is_some_and(|h| nd.subgroups.contains(&h)) {
                c.circle(x, y, r + 5.0, None, Some((pal::ACCENT, 3.0)));
            }
        }
        // labels (identification) when there is room
        let max_row = lay
            .rows
            .iter()
            .map(|row| lay.nodes.iter().filter(|n| n.order == row.order).count())
            .max()
            .unwrap_or(1);
        let room = pw as f32 / max_row as f32;
        if room > 30.0 * ts {
            for nd in &lay.nodes {
                let s = &lat.subgroups[nd.subgroups[0]];
                let iso = format!("≅ {}", s.identification.name.replace(" × ", "×"));
                let mut name = if nd.order == g.order() {
                    "G".to_owned()
                } else {
                    s.name.clone()
                };
                if nd.class_size > 1 && by_class {
                    name = format!("{name} ({} conj.)", nd.class_size);
                }
                let (x, y) = (sx(nd.x), sy(nd.y) + r + 4.0);
                let wn = c.text_width(&name);
                let wi = c.text_width(&iso);
                if wn < room - 6.0 {
                    c.label(x - wn / 2.0, y, &name, pal::INK);
                    if wi < room - 6.0 {
                        c.label(x - wi / 2.0, y + c.text_height() + 5.0, &iso, pal::MUTED);
                    }
                } else if wi < room - 6.0 {
                    c.label(x - wi / 2.0, y, &iso, pal::MUTED);
                }
            }
        }
        c.title(&format!("Subgroup lattice of {}", g.name()));
        c.legend(&[
            (LegendMark::Filled(pal::STABLE), "normal"),
            (LegendMark::Hollow(pal::MUTED), "not normal"),
        ]);
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: None,
    })
}
