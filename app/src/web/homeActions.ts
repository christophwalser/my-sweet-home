// What can be done with the homes of the server, with the questions it takes. Used by the list
// of homes and by the editor. Each action resolves with the name of the home afterwards, or
// null if it was cancelled; errors go to the caller.

import { errorText } from "../errorText";
import { formatDateTime, formatNumber, t } from "../i18n";
import { prefs } from "../preferences";
import { askChoice, askConfirm, askText } from "../ui/ask";
import { type Conflict, homes, type ListedHome, ServerError } from "./homes";

/** Name of the home in a file, or null if it is no home file. */
export function nameOfFile(file: string): string | null {
  return file.match(/^(.+)\.sh3d$/i)?.[1] ?? null;
}

export function formatSize(bytes: number): string {
  if (bytes < 1e6) return `${formatNumber(bytes / 1e3, 0)} KB`;
  return `${formatNumber(bytes / 1e6, bytes < 1e7 ? 1 : 0)} MB`;
}

/** Tells that others work on the home or that it has unsaved changes; "" if neither. */
export function stateText({ browsers, unsaved }: ListedHome): string {
  if (browsers === 0) return unsaved ? t("The home has unsaved changes.") : "";
  const open =
    browsers === 1
      ? t("The home is open in a browser.")
      : t("The home is open in {n} browsers.", { n: browsers });
  return unsaved ? `${open} ${t("It has unsaved changes.")}` : open;
}

const paragraphs = (...texts: string[]) => texts.filter(Boolean).join("\n\n");

/** Compares the home on the server with a file that has its name. */
export function conflictText(
  home: ListedHome,
  file: { size: number; lastModified: number },
): string {
  const facts = (time: number, size: number) =>
    `${formatDateTime(new Date(time))}, ${formatSize(size)}`;
  return paragraphs(
    [
      t("On the server: {facts}", { facts: facts(home.modified, home.size) }),
      t("This file: {facts}", { facts: facts(file.lastModified, file.size) }),
    ].join("\n"),
    stateText(home),
    t("The replaced home stays in the backup folder of the server."),
  );
}

const isCode = (e: unknown, ...codes: string[]) =>
  e instanceof ServerError && codes.includes(e.code);

/** Asks for a name until `run` accepts it. */
async function askName(
  question: { title: string; message?: string; confirm: string; value?: string },
  run: (name: string) => Promise<string>,
): Promise<string | null> {
  let { message, value } = question;
  for (;;) {
    const name = await askText({ ...question, message, value, label: t("Name") });
    if (name === null) return null;
    try {
      return await run(name);
    } catch (e) {
      if (!isCode(e, "name", "exists")) throw e;
      message = errorText(e);
      value = name;
    }
  }
}

async function findHome(name: string): Promise<ListedHome | undefined> {
  return (await homes.list()).find((h) => h.name === name);
}

export function newHome(): Promise<string | null> {
  return askName({ title: t("New home"), confirm: t("Create"), value: t("New home") }, (name) =>
    homes.create(name, prefs().newWallHeight),
  );
}

export async function uploadHome(file: File): Promise<string | null> {
  const name = nameOfFile(file.name);
  if (name === null) {
    throw new Error(`no home file: ${file.name}`);
  }
  for (;;) {
    const existing = await findHome(name);
    let conflict: Conflict = "fail";
    if (existing) {
      const answer = await askChoice({
        title: t('Replace "{name}"?', { name }),
        message: conflictText(existing, file),
        buttons: [
          { id: "keep", label: t("Keep both") },
          { id: "replace", label: t("Replace"), danger: true },
        ],
        cancel: t("Cancel"),
      });
      if (answer === null) return null;
      conflict = answer as Conflict;
    }
    try {
      return await homes.upload(file, name, conflict);
    } catch (e) {
      // Another browser created it meanwhile
      if (!isCode(e, "exists") || conflict !== "fail") throw e;
    }
  }
}

/** The home as it is now: the list may be older than the last change in another window. */
async function current(home: ListedHome): Promise<ListedHome> {
  return (await findHome(home.name)) ?? home;
}

export async function renameHome(home: ListedHome): Promise<string | null> {
  const { name } = home;
  const now = await current(home);
  return askName(
    {
      title: t('Rename "{name}"', { name }),
      message: stateText(now) || undefined,
      confirm: t("Rename"),
      value: name,
    },
    async (to) => (to === name ? name : homes.rename(name, to)),
  );
}

/** Saves the open home of this browser (`client`) under another name, which it has from then on. */
export function saveHomeAs(home: string, client: string): Promise<string | null> {
  return askName({ title: t("Save as"), confirm: t("Save"), value: home }, async (to) => {
    try {
      return await homes.saveAs(home, client, to, "fail");
    } catch (e) {
      if (!isCode(e, "exists")) throw e;
      const replace = await askConfirm({
        title: t('Replace "{name}"?', { name: to }),
        message: t("The replaced home stays in the backup folder of the server."),
        confirm: t("Replace"),
        danger: true,
      });
      // Otherwise asks for another name
      if (!replace) throw e;
      return homes.saveAs(home, client, to, "replace");
    }
  });
}

/** Goes back to the home as it was saved last, in every browser that has it open. */
export async function discardChanges(name: string): Promise<string | null> {
  const sure = await askConfirm({
    title: t("Discard the changes?"),
    message: t('"{name}" goes back to the state in which it was saved last.', { name }),
    confirm: t("Discard"),
    danger: true,
  });
  if (!sure) return null;
  await homes.discard(name);
  return name;
}

/** Asks which state of a home with unsaved changes is meant; false: cancelled. */
async function settleChanges(name: string, title: string): Promise<boolean> {
  if (!(await findHome(name))?.unsaved) return true;
  const answer = await askChoice({
    title,
    message: t("The home has unsaved changes."),
    buttons: [
      { id: "save", label: t("Save first") },
      { id: "saved", label: t("Use the saved state") },
    ],
    cancel: t("Cancel"),
  });
  if (answer === "save") await homes.save(name);
  return answer !== null;
}

export async function duplicateHome(name: string): Promise<string | null> {
  if (!(await settleChanges(name, t('Duplicate "{name}"', { name })))) return null;
  return homes.duplicate(name);
}

export async function downloadHome(name: string): Promise<string | null> {
  if (!(await settleChanges(name, t('Download "{name}"', { name })))) return null;
  const link = document.createElement("a");
  link.href = homes.fileUrl(name);
  link.download = `${name}.sh3d`;
  link.click();
  return name;
}

export async function deleteHome(home: ListedHome): Promise<string | null> {
  const { name } = home;
  const now = await current(home);
  const sure = await askConfirm({
    title: t('Delete "{name}"?', { name }),
    message: paragraphs(
      stateText(now),
      t("The deleted home stays in the backup folder of the server."),
    ),
    confirm: t("Delete"),
    danger: true,
  });
  if (!sure) return null;
  await homes.remove(name);
  return name;
}
