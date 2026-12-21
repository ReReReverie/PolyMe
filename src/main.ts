import { invoke } from "@tauri-apps/api/core";
import "./style.css";

type PdfViewer = "chrome" | "firefox" | "edge" | "acrobat";
type HtmlViewer = "chrome" | "firefox" | "edge";
interface Fields {
  title: string;
  description: string;
  pdf_viewer: PdfViewer;
  html_viewer: HtmlViewer;
}
interface Loaded {
  fields: Fields;
  preview: string;
}

function element<T extends HTMLElement>(selector: string): T {
  const result = document.querySelector<T>(selector);
  if (!result) throw new Error(`Missing element: ${selector}`);
  return result;
}

const editor = element<HTMLFieldSetElement>("#editor");
const preview = element<HTMLImageElement>("#preview");
const title = element<HTMLInputElement>("#title");
const description = element<HTMLTextAreaElement>("#description");
const pdf = element<HTMLSelectElement>("#pdf");
const html = element<HTMLSelectElement>("#html");
const status = element<HTMLElement>("#status");

function fields(): Fields {
  return {
    title: title.value,
    description: description.value,
    pdf_viewer: pdf.value as PdfViewer,
    html_viewer: html.value as HtmlViewer,
  };
}

function display(loaded: Loaded): void {
  preview.src = loaded.preview;
  title.value = loaded.fields.title;
  description.value = loaded.fields.description;
  pdf.value = loaded.fields.pdf_viewer;
  html.value = loaded.fields.html_viewer;
}

async function run(action: () => Promise<void>): Promise<void> {
  editor.disabled = true;
  status.textContent = "Working…";
  try {
    await action();
  } catch (error: unknown) {
    status.textContent = String(error);
  } finally {
    editor.disabled = false;
  }
}

void run(async () => {
  display(await invoke<Loaded>("initial"));
  status.textContent = "Ready.";
});

element<HTMLButtonElement>("#import").addEventListener("click", () => void run(async () => {
  const result = await invoke<string | null>("import_image");
  if (result) preview.src = result;
  status.textContent = result ? "Image replaced." : "Import canceled.";
}));

element<HTMLButtonElement>("#open").addEventListener("click", () => void run(async () => {
  const result = await invoke<Loaded | null>("open_project");
  if (result) display(result);
  status.textContent = result ? "Project opened." : "Open canceled.";
}));

for (const [selector, command, label] of [
  ["#save", "save_project", "Project"],
  ["#export", "export_project", "Export"],
] as const) {
  element<HTMLButtonElement>(selector).addEventListener("click", () => void run(async () => {
    const path = await invoke<string | null>(command, { fields: fields() });
    status.textContent = path ? `${label} saved to ${path}` : `${label} canceled.`;
  }));
}
