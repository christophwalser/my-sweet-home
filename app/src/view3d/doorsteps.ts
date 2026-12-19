// The floor under doors, windows and wall openings that stand on the floor. The opening is cut
// through the whole wall from 0 cm up, so the part of the wall under it (the doorstep) is
// covered here: by the floor of a room beside it or by a stone threshold. What covers which
// part is computed by the backend (`msh_geometry::doorstep`, `OpenedHome.doorsteps`).

import * as THREE from "three";
import { docResourceUrl } from "../api";
import type { OpenedHome, Piece } from "../model";
import { forEachPiece } from "../model";
import { DEFAULT_THRESHOLD_COLOR, thresholdOf } from "../plan2d/stair";
import {
  DEFAULT_FLOOR_THICKNESS,
  type LevelInfo,
  loadTiledTexture,
  roomFloorMaterials,
} from "./buildScene";

/**
 * Depth offset of doorsteps: pulled towards the camera. Walls of upper levels reach down through
 * the floor slab, so the cut of a door at 0 cm leaves a face of the wall exactly at the top of
 * the doorstep; the doorstep has to win there (floors are pushed back instead, so furniture
 * standing on them wins).
 */
const DOORSTEP_OFFSET_UNITS = -2;

/** The materials with the depth offset of doorsteps. */
function inFront(materials: [THREE.Material, THREE.Material]): [THREE.Material, THREE.Material] {
  for (const m of materials) {
    m.polygonOffset = true;
    m.polygonOffsetFactor = 0;
    m.polygonOffsetUnits = DOORSTEP_OFFSET_UNITS;
  }
  return materials;
}

/** Materials of a stone threshold: its top (color or texture) and its edges. */
function thresholdMaterials(
  opened: OpenedHome,
  piece: Piece | undefined,
  requestRender: () => void,
): [THREE.Material, THREE.Material] {
  const data = piece ? thresholdOf(piece) : null;
  const color = new THREE.Color(data?.color ?? DEFAULT_THRESHOLD_COLOR);
  const params = {
    polygonOffset: true,
    polygonOffsetFactor: 0,
    polygonOffsetUnits: DOORSTEP_OFFSET_UNITS,
  };
  const top = new THREE.MeshLambertMaterial({ ...params, color });
  if (data?.texture) {
    top.color.set(0xffffff);
    top.map = loadTiledTexture(
      docResourceUrl(opened.id, data.texture.image),
      data.texture,
      requestRender,
    );
  }
  return [top, new THREE.MeshLambertMaterial({ ...params, color })];
}

/** Doorsteps of the shown levels: meshes named `doorstep:<piece id>`, one per part. */
export function buildDoorsteps(
  opened: OpenedHome,
  levels: Map<string | null, LevelInfo>,
  shown: Set<string | null>,
  requestRender: () => void,
): THREE.Group {
  const group = new THREE.Group();
  group.name = "doorsteps";
  const pieces = new Map<string, Piece>();
  forEachPiece(opened.home.furniture, (p) => {
    if (p.attrs.id) pieces.set(p.attrs.id, p);
  });
  const rooms = new Map(opened.home.rooms.map((r) => [r.attrs.id ?? "", r]));
  for (const step of opened.doorsteps ?? []) {
    if (!shown.has(step.level)) continue;
    const level = levels.get(step.level) ?? levels.get(null);
    const thickness = Math.max(level?.floorThickness ?? DEFAULT_FLOOR_THICKNESS, 0.1);
    for (const part of step.parts) {
      const room = part.room ? rooms.get(part.room) : undefined;
      const materials = inFront(
        room
          ? roomFloorMaterials(opened, room, requestRender)
          : thresholdMaterials(opened, pieces.get(step.id), requestRender),
      );
      const shape = new THREE.Shape(part.polygon.map(([x, y]) => new THREE.Vector2(x, y)));
      const geometry = new THREE.ExtrudeGeometry(shape, {
        depth: part.top + thickness,
        bevelEnabled: false,
      });
      geometry.rotateX(Math.PI / 2); // top at 0, bottom at -depth
      const mesh = new THREE.Mesh(geometry, materials);
      mesh.position.y = (level?.elevation ?? 0) + part.top;
      mesh.name = `doorstep:${step.id}`;
      group.add(mesh);
    }
  }
  return group;
}
