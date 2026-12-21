import { invoke } from "@tauri-apps/api/core";
import "./style.css";

type PdfViewer = "chrome" | "firefox" | "edge" | "acrobat";
type HtmlViewer = "chrome" | "firefox" | "edge";
type Source = "jpeg" | "pdf" | "html";

interface Preferences {
  pdf_viewer: PdfViewer;
  html_viewer: HtmlViewer;
}

interface Snapshot {
  jpeg: string | null;
  pdf: string | null;
  html: string | null;
  preview: string | null;
  preferences: Preferences;
  notice?: string | null;
}

function element<T extends HTMLElement>(selector: string): T {
  const result = document.querySelector<T>(selector);
  if (!result) throw new Error(`Missing element: ${selector}`);
  return result;
}

const editor = element<HTMLFieldSetElement>("#editor");
const open = element<HTMLButtonElement>("#open");
const exportButton = element<HTMLButtonElement>("#export");
const retry = element<HTMLButtonElement>("#retry");
const preview = element<HTMLImageElement>("#preview");
const placeholder = element<HTMLElement>("#placeholder");
const pdfViewer = element<HTMLSelectElement>("#pdf");
const htmlViewer = element<HTMLSelectElement>("#html");
const status = element<HTMLElement>("#status");
const readiness = element<HTMLElement>("#readiness");
const sources: Source[] = ["jpeg", "pdf", "html"];
let current: Snapshot | null = null;
let busy = false;

function preferences(): Preferences {
  return {
    pdf_viewer: pdfViewer.value as PdfViewer,
    html_viewer: htmlViewer.value as HtmlViewer,
  };
}

function updateControls(): void {
  const count = sources.filter((source) => current?.[source] != null).length;
  readiness.textContent = `${count} of 3 selected`;
  editor.disabled = busy || current === null;
  open.disabled = busy || current === null;
  exportButton.disabled = busy || count !== sources.length;
  retry.disabled = busy;
  editor.setAttribute("aria-busy", String(busy));
}

function display(snapshot: Snapshot, applyPreferences: boolean): void {
  current = snapshot;
  for (const source of sources) {
    const name = snapshot[source];
    element<HTMLElement>(`#${source}-name`).textContent = name ?? "No file selected";
    const state = element<HTMLElement>(`#${source}-state`);
    state.textContent = name ? "Selected" : "Empty";
    state.classList.toggle("selected", name !== null);
    element<HTMLButtonElement>(`#choose-${source}`).textContent =
      `${name ? "Replace" : "Choose"} ${source.toUpperCase()}`;
  }
  if (snapshot.preview) {
    preview.src = snapshot.preview;
  } else {
    preview.removeAttribute("src");
  }
  preview.hidden = !snapshot.preview;
  placeholder.hidden = !!snapshot.preview;
  if (applyPreferences) {
    pdfViewer.value = snapshot.preferences.pdf_viewer;
    htmlViewer.value = snapshot.preferences.html_viewer;
  }
  updateControls();
}

function message(value: string, error = false): void {
  status.textContent = value;
  status.classList.toggle("error", error);
}

async function run(label: string, action: () => Promise<void>): Promise<void> {
  if (busy) return;
  busy = true;
  updateControls();
  message(label);
  try {
    await action();
  } catch (error: unknown) {
    message(error instanceof Error ? error.message : String(error), true);
  } finally {
    busy = false;
    updateControls();
  }
}

function initialize(): void {
  void run("Loading workspace…", async () => {
    try {
      display(await invoke<Snapshot>("initial"), true);
      retry.hidden = true;
      message(current?.notice ?? "Workspace ready.");
    } catch (error: unknown) {
      retry.hidden = false;
      throw error;
    }
  });
}

for (const [source, command] of [
  ["jpeg", "import_image"],
  ["pdf", "import_pdf"],
  ["html", "import_html"],
] as const) {
  element<HTMLButtonElement>(`#choose-${source}`).addEventListener("click", () => {
    void run(`Choosing ${source.toUpperCase()}…`, async () => {
      const result = await invoke<Snapshot | null>(command);
      if (result) display(result, false);
      message(result ? `${source.toUpperCase()} selected.` : "Selection canceled.");
    });
  });
}

open.addEventListener("click", () => {
  void run("Opening project…", async () => {
    const result = await invoke<Snapshot | null>("open_project");
    if (result) display(result, true);
    message(result ? (result.notice ?? "Project opened.") : "Open canceled.");
  });
});

for (const [selector, command, label] of [
  ["#save", "save_project", "Project"],
  ["#export", "export_project", "Export"],
] as const) {
  element<HTMLButtonElement>(selector).addEventListener("click", () => {
    void run(`${label === "Project" ? "Saving project" : "Exporting file"}…`, async () => {
      const path = await invoke<string | null>(command, { preferences: preferences() });
      message(path ? `${label} saved to ${path}` : `${label} canceled.`);
    });
  });
}

retry.addEventListener("click", initialize);
initialize();
