//! Scene assembly shared by the desktop app and headless tools: turns a body and a simulation
//! snapshot into draw meshes for the software renderer.

use crate::body::{Body, Measurements};
use crate::fabric::Fabric;
use crate::geom::V3;
use crate::render::{floor_mesh, rgb_lin, DrawMesh, Shade};
use crate::sim::Topology;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Fabric,
    Stretch,
    Mesh,
}

#[derive(Default)]
pub struct PieceBuf {
    pub piece_id: u32,
    pub pos: Vec<V3>,
    pub nrm: Vec<V3>,
    pub uv: Vec<[f32; 2]>,
    pub strain: Vec<f32>,
    pub tris: Vec<[u32; 3]>,
}

type MeshData = (Vec<V3>, Vec<V3>, Vec<[u32; 3]>);

#[derive(Default)]
pub struct SceneCache {
    body_m: Option<Measurements>,
    body: Option<MeshData>,
    floor: Option<MeshData>,
    topo_version: u64,
    pub pieces: Vec<PieceBuf>,
}

impl SceneCache {
    pub fn update_body(&mut self, body: &Body) {
        if self.body_m != Some(body.m) {
            self.body = Some(body.mesh());
            self.body_m = Some(body.m);
        }
        if self.floor.is_none() {
            self.floor = Some(floor_mesh(78.0, 96));
        }
    }

    /// Copy particle data into per-piece buffers (positions and normals are shared across seams,
    /// so the garment shades smoothly over them).
    pub fn update_cloth(&mut self, topo: &Topology, pos: &[V3], nrm: &[V3], strain: &[f32]) {
        if topo.version != self.topo_version || self.pieces.len() != topo.pieces.len() {
            self.pieces = topo
                .pieces
                .iter()
                .map(|rp| PieceBuf { piece_id: rp.piece_id, uv: rp.uv.clone(), tris: rp.tris.clone(), ..Default::default() })
                .collect();
            self.topo_version = topo.version;
        }
        for (buf, rp) in self.pieces.iter_mut().zip(topo.pieces.iter()) {
            buf.pos.clear();
            buf.nrm.clear();
            buf.strain.clear();
            for &g in &rp.map {
                let g = g as usize;
                buf.pos.push(pos.get(g).copied().unwrap_or([0.0; 3]));
                buf.nrm.push(nrm.get(g).copied().unwrap_or([0.0, 1.0, 0.0]));
                buf.strain.push(strain.get(g).copied().unwrap_or(0.0));
            }
        }
    }

    pub fn clear_cloth(&mut self) {
        self.pieces.clear();
        self.topo_version = 0;
    }

    pub fn draw_list<'a>(&'a self, fabric: &Fabric, view: View, show_form: bool) -> Vec<DrawMesh<'a>> {
        self.draw_list_looks(fabric, &[], view, show_form)
    }

    /// Like `draw_list`, with per-piece surface overrides `(piece id, look)`.
    pub fn draw_list_looks<'a>(&'a self, fabric: &Fabric, looks: &[(u32, crate::fabric::Look)], view: View, show_form: bool) -> Vec<DrawMesh<'a>> {
        let mut out = Vec::new();
        if let Some((p, n, t)) = &self.floor {
            out.push(DrawMesh { pos: p, nrm: n, uv: None, scalar: None, tris: t, shade: Shade::Floor, two_sided: false, cast_shadow: false });
        }
        if show_form {
            if let Some((p, n, t)) = &self.body {
                out.push(DrawMesh { pos: p, nrm: n, uv: None, scalar: None, tris: t, shade: Shade::Form, two_sided: false, cast_shadow: true });
            }
        }
        let base = fabric.look();
        for b in &self.pieces {
            let look = looks.iter().find(|(id, _)| *id == b.piece_id).map(|l| l.1).unwrap_or(base);
            let color = rgb_lin(look.color);
            let shade = match view {
                View::Fabric => Shade::Fabric { color, print: look.print, tile: look.print.tile_cm(), sheen: look.sheen },
                View::Stretch => Shade::Strain,
                View::Mesh => Shade::Wire { color },
            };
            out.push(DrawMesh { pos: &b.pos, nrm: &b.nrm, uv: Some(&b.uv), scalar: Some(&b.strain), tris: &b.tris, shade, two_sided: true, cast_shadow: true });
        }
        out
    }
}
