// The threshold of doors, windows and wall openings that stand on the floor: chosen
// automatically (a stone threshold for doors to the outside, none inside), none (the floors
// of the rooms meet under the door leaf) or a stone threshold of a height, color or texture.

import { t } from "../i18n";
import type { Piece } from "../model";
import { DEFAULT_THRESHOLD_COLOR, thresholdOf } from "../plan2d/stair";
import { Field, Section, SelectField } from "./fields";
import TextureField from "./TextureField";

type Run = (command: string, params: Record<string, unknown>) => Promise<unknown>;

/** The value all items share, or mixed. */
function common<T>(values: T[]): { value: T | undefined; mixed: boolean } {
  const same = values.every((v) => v === values[0]);
  return { value: same ? values[0] : undefined, mixed: !same };
}

/** Whether the threshold section applies to a piece: a door, window or opening at 0 cm. */
export function hasThreshold(p: Piece): boolean {
  return p.kind === "DoorOrWindow" && Math.abs(p.attrs.elevation ?? 0) <= 0.01;
}

export default function ThresholdSection({ pieces, run }: { pieces: Piece[]; run: Run }) {
  const ids = pieces.map((p) => p.attrs.id).filter((id): id is string => !!id);
  const data = pieces.map((p) => thresholdOf(p));
  const mode = common(data.map((d) => d?.mode ?? "auto"));
  const update = (values: Record<string, unknown>) =>
    void run("door_threshold_update", { ids, ...values });
  const stone = mode.value === "stone";
  const height = common(data.map((d) => d?.height ?? 2));
  const color = common(data.map((d) => d?.color ?? DEFAULT_THRESHOLD_COLOR));
  const texture = common(data.map((d) => d?.texture?.image ?? null));
  return (
    <Section
      id="piece.threshold"
      title={t("Threshold")}
      hint={t("What covers the floor under the door where it passes through the wall")}
    >
      <SelectField
        label={t("Threshold")}
        value={mode.value ?? ""}
        mixed={mode.mixed}
        options={[
          ["auto", t("Automatic")],
          ["none", t("None")],
          ["stone", t("Stone")],
        ]}
        onCommit={(v) => update({ mode: v })}
      />
      {mode.value === "auto" && (
        <p className="muted small">
          {t(
            "Doors to the outside get a stone threshold; between rooms the floors meet under the door leaf.",
          )}
        </p>
      )}
      {stone && (
        <>
          <Field
            label={t("Height")}
            type="number"
            unit="cm"
            value={height.value}
            mixed={height.mixed}
            onCommit={(v) => update({ mode: "stone", height: Number(v) })}
          />
          <Field
            label={t("Color")}
            type="color"
            value={color.value}
            mixed={color.mixed}
            onCommit={(v) => update({ mode: "stone", color: String(v) })}
          />
          <TextureField
            label={t("Texture")}
            current={texture.mixed ? null : (data[0]?.texture ?? null)}
            mixed={texture.mixed}
            onCommit={(v) => update({ mode: "stone", texture: v })}
          />
        </>
      )}
    </Section>
  );
}
