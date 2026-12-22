// Section planes that cut the home open in the 3D view (drawn by select3d.ts).

/** Side of the plan a vertical section cuts away from. */
export type SectionSide = "front" | "left" | "back" | "right";

export type Section = {
  /** Everything above this height (cm above the ground) is cut away; null: no cut */
  horizontal: number | null;
  /** Vertical cut: the share (0..1) of the home cut away, counted from `side` */
  vertical: { side: SectionSide; position: number } | null;
};

export const NO_SECTION: Section = { horizontal: null, vertical: null };
