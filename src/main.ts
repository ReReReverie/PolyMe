import { invoke } from "@tauri-apps/api/core";
import { setupTutorial } from "./tutorial";
import { Onboarding, type Slot, type Step } from "./onboarding";
import "./style.css";

type PdfViewer = "chrome" | "firefox" | "edge" | "acrobat";
type HtmlViewer = "chrome" | "firefox" | "edge";
type Source = "jpeg" | "pdf" | "html";
type RebuildAction = "copy" | "replace";

interface RebuildSource {
  name: string;
  bytes: number;
  format: Source;
  kind: "combined" | "standalone";
}
type Mode = "preserve" | "optimize" | "custom";

interface ExportSettings {
  mode: Mode;
  quality: number;
  max_edge: number;
  compress_pdf: boolean;
}

interface SizeEstimate {
  total_bytes: number;
  jpeg_bytes: number;
  pdf_bytes: number;
  html_bytes: number;
  overhead_bytes: number;
}

interface Preferences {
  pdf_viewer: PdfViewer;
  html_viewer: HtmlViewer;
  settings: ExportSettings;
}

interface Snapshot {
  jpeg: string | null;
  pdf: string | null;
  html: string | null;
  preview: string | null;
  sizes: Record<Source, number | null>;
  preferences: Preferences;
  notice?: string | null;
  opened_format?: Source | null;
}

function element<T extends Element>(selector: string): T {
  const result = document.querySelector<T>(selector);
  if (!result) throw new Error(`Missing element: ${selector}`);
  return result;
}

const editor = element<HTMLFieldSetElement>("#editor");
const menuButton = element<HTMLButtonElement>("#file-menu-button");
const menuItems = element<HTMLElement>("#file-menu-items");
const menuActions = Array.from(menuItems.querySelectorAll<HTMLButtonElement>("button[data-action]"));
const open = element<HTMLButtonElement>("#open");
const rebuild = element<HTMLButtonElement>("#rebuild");
const rebuildDialog = element<HTMLDialogElement>("#rebuild-dialog");
const rebuildFields = element<HTMLFieldSetElement>("#rebuild-fields");
const rebuildFormat = element<HTMLSelectElement>("#rebuild-format");
const rebuildActions = Array.from(document.querySelectorAll<HTMLInputElement>('input[name="rebuild-action"]'));
const rebuildSubmit = element<HTMLButtonElement>("#rebuild-submit");
const rebuildCancel = element<HTMLButtonElement>("#rebuild-cancel");
const rebuildStatus = element<HTMLElement>("#rebuild-status");
const exportButton = element<HTMLButtonElement>("#export");
const exportFormat = element<HTMLSelectElement>("#export-format");
const saveChoice = element<HTMLDialogElement>("#save-choice");
const retry = element<HTMLButtonElement>("#retry");
const preview = element<HTMLImageElement>("#preview");
const placeholder = element<SVGElement>("#placeholder");
const pdfViewer = element<HTMLSelectElement>("#pdf");
const htmlViewer = element<HTMLSelectElement>("#html");
const status = element<HTMLElement>("#status");
const readiness = element<HTMLElement>("#readiness");
const modeInputs = Array.from(document.querySelectorAll<HTMLInputElement>('input[name="mode"]'));
const quality = element<HTMLInputElement>("#quality");
const maxEdge = element<HTMLInputElement>("#max-edge");
const compressPdf = element<HTMLInputElement>("#compress-pdf");
const customSettings = element<HTMLElement>("#custom-settings");
const modeHint = element<HTMLElement>("#mode-hint");
const estimateTotal = element<HTMLElement>("#estimate-total");
const estimateStatus = element<HTMLElement>("#estimate-status");
const breakdown = element<HTMLElement>("#breakdown");
const retryEstimate = element<HTMLButtonElement>("#retry-estimate");
const sources: Source[] = ["jpeg", "pdf", "html"];
let current: Snapshot | null = null;
let hasCombinedFile = false;
let busy = false;
let rebuildPending = false;
let rebuildSource: RebuildSource | null = null;
let revision = 0;
let estimatedRevision = -1;
let estimating = false;
let estimateTimer: ReturnType<typeof setTimeout> | undefined;
let lastCustom = { quality: 85, max_edge: 0, compress_pdf: true };
let onboarding: Onboarding<Snapshot> | null = null;
let renderedStep: Step | null = null;
let pickerWasPending = false;

const onboardingPanel = element<HTMLElement>("#onboarding");
const workspaceShell = element<HTMLElement>("#workspace-shell");
const onboardingTitle = element<HTMLElement>("#onboarding-title");
const onboardingError = element<HTMLElement>("#onboarding-error");
const onboardingNo = element<HTMLButtonElement>("#onboarding-no");
const onboardingYes = element<HTMLButtonElement>("#onboarding-yes");
const onboardingChoose = element<HTMLButtonElement>("#onboarding-choose");
const pickerArt = element<HTMLElement>("#onboarding-picker-art");
const pickerArtUse = element<SVGUseElement>("#onboarding-art-use");
const progress = element<HTMLElement>("#onboarding-progress");
const progressCount = element<HTMLElement>("#onboarding-count");
const progressItems = Array.from(progress.querySelectorAll("li"));
const lessonArt: Record<Slot, string> = { jpeg: "photo-art", pdf: "pdf-art", html: "html-art" };
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
let introAnimation: Animation | null = null;
reducedMotion.addEventListener("change", () => {
  if (reducedMotion.matches) introAnimation?.cancel();
});
const importCommands: Record<Slot, string> = {
  jpeg: "import_image", pdf: "import_pdf", html: "import_html",
};

function renderOnboarding(): void {
  if (!onboarding) return;
  const { step, pending, error } = onboarding;
  const changed = renderedStep !== step;
  renderedStep = step;
  const enteringEditor = step === "editor";
  onboardingPanel.hidden = enteringEditor;
  workspaceShell.hidden = !enteringEditor;
  if (enteringEditor) {
    if (changed) menuButton.focus();
    return;
  }
  const titles: Record<Exclude<Step, "editor">, string> = {
    question: "Is this your first time?",
    welcome: "Hi, welcome to PolyMe!",
    overview: "Your photo, résumé, and portfolio in one file.",
    jpeg: "Let’s get started!",
    pdf: "Add your résumé.",
    html: "Add your portfolio.",
  };
  const slot = step === "jpeg" || step === "pdf" || step === "html" ? step : null;
  onboardingTitle.textContent = titles[step];
  if (changed) {
    introAnimation?.cancel();
    introAnimation = null;
    if ((step === "welcome" || step === "overview") && !reducedMotion.matches) {
      introAnimation = onboardingTitle.animate(
        [{ opacity: 0.65, transform: "translateY(5px)" }, { opacity: 1, transform: "translateY(0)" }],
        { duration: 300, easing: "ease-out" },
      );
    }
  }
  element<HTMLElement>("#onboarding-art").hidden = step !== "overview";
  pickerArt.hidden = !slot;
  progress.hidden = !slot;
  element<HTMLElement>("#onboarding-html-hint").hidden = slot !== "html";
  if (slot) {
    pickerArtUse.setAttribute("href", `#${lessonArt[slot]}`);
    // The controller advances only after accepting each required source.
    const accepted = sources.indexOf(slot);
    progressCount.textContent = `${accepted} of 3 files selected`;
    progressItems.forEach((item, index) => {
      item.classList.toggle("accepted", index < accepted);
      if (index === accepted) item.setAttribute("aria-current", "step");
      else item.removeAttribute("aria-current");
      const status = item.querySelector(".sr-only");
      if (status) status.textContent = index < accepted ? ", accepted" : index === accepted ? ", current" : ", pending";
    });
  }
  onboardingError.textContent = error;
  onboardingNo.hidden = onboardingYes.hidden = step !== "question";
  onboardingChoose.hidden = !slot;
  onboardingChoose.textContent = slot === "html" ? "Choose HTML / ZIP" : slot ? `Choose ${slot === "jpeg" ? "JPG" : "PDF"}` : "";
  for (const button of [onboardingNo, onboardingYes, onboardingChoose]) {
    button.disabled = pending;
  }
  onboardingPanel.setAttribute("aria-busy", String(pending));
  if (changed) onboardingTitle.focus();
  else if (pickerWasPending && !pending && slot) onboardingChoose.focus();
  pickerWasPending = pending;
}

function startOnboarding(): void {
  if (!onboarding) {
    const profile = {
      getItem: (key: string) => window.localStorage.getItem(key),
      setItem: (key: string, value: string) => window.localStorage.setItem(key, value),
    };
    onboarding = new Onboarding<Snapshot>(
      profile,
      (slot) => invoke<Snapshot | null>(importCommands[slot]),
      (snapshot) => display(snapshot, false),
      renderOnboarding,
    );
  }
  renderOnboarding();
}

onboardingNo.addEventListener("click", () => onboarding?.answer(false));
onboardingYes.addEventListener("click", () => onboarding?.answer(true));
onboardingChoose.addEventListener("click", () => { void onboarding?.choose(); });

function selectedMode(): Mode {
  return (modeInputs.find((input) => input.checked)?.value ?? "preserve") as Mode;
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KiB", "MiB", "GiB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}

function settings(): ExportSettings | null {
  if (selectedMode() === "custom") {
    quality.setAttribute("aria-invalid", String(!quality.validity.valid || quality.value === ""));
    maxEdge.setAttribute("aria-invalid", String(!maxEdge.validity.valid || maxEdge.value === ""));
    if (!quality.validity.valid || !maxEdge.validity.valid ||
        quality.value === "" || maxEdge.value === "") return null;
    lastCustom = {
      quality: quality.valueAsNumber,
      max_edge: maxEdge.valueAsNumber,
      compress_pdf: compressPdf.checked,
    };
  }
  return { mode: selectedMode(), ...lastCustom };
}

function showMode(): void {
  customSettings.hidden = selectedMode() !== "custom";
  modeHint.textContent = {
    preserve: "Keep original JPEG quality and metadata, which may include location.",
    optimize: "Use quality 78 and up to 1600 px when smaller. The original may retain location metadata.",
    custom: "Set JPEG quality, image dimensions and PDF compression.",
  }[selectedMode()] ?? "";
}

function completeSources(): boolean {
  return sources.every((source) => current?.[source] != null);
}

function preferences(): Preferences {
  const selected = settings();
  if (selected === null) throw new Error("Enter valid export settings before continuing.");
  return {
    pdf_viewer: pdfViewer.value as PdfViewer,
    html_viewer: htmlViewer.value as HtmlViewer,
    settings: selected,
  };
}

function updateControls(): void {
  const count = sources.filter((source) => current?.[source] != null).length;
  readiness.textContent = `${count} of 3 selected`;
  editor.disabled = busy || current === null;
  open.disabled = busy || current === null;
  rebuild.disabled = busy || current === null;
  exportButton.disabled = busy || count !== sources.length || estimatedRevision !== revision;
  element<HTMLButtonElement>("#save").disabled = exportButton.disabled;
  retry.disabled = busy;
  editor.setAttribute("aria-busy", String(busy));
  for (const item of menuActions) {
    const action = element<HTMLButtonElement>(`#${item.dataset.action}`);
    item.disabled = action.disabled;
  }
}

function setupFileMenu(): void {
  function closeMenu(restoreFocus = false): void {
    menuItems.hidden = true;
    menuButton.setAttribute("aria-expanded", "false");
    if (restoreFocus) menuButton.focus();
  }

  function openMenu(): void {
    menuItems.hidden = false;
    menuButton.setAttribute("aria-expanded", "true");
    menuActions.find((item) => !item.disabled)?.focus();
  }

  menuButton.addEventListener("click", () => {
    if (menuItems.hidden) openMenu();
    else closeMenu(true);
  });
  menuButton.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      openMenu();
      if (event.key === "ArrowUp") menuActions.filter((item) => !item.disabled).at(-1)?.focus();
    } else if (event.key === "Escape") {
      closeMenu(true);
    }
  });
  menuItems.addEventListener("keydown", (event) => {
    const enabled = menuActions.filter((item) => !item.disabled);
    const index = enabled.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "Escape" || event.key === "Tab") {
      if (event.key === "Escape") event.preventDefault();
      closeMenu(true);
    } else if (["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key) && enabled.length) {
      event.preventDefault();
      const nextIndex = event.key === "Home" ? 0 : event.key === "End" ? enabled.length - 1 :
        (index + (event.key === "ArrowDown" ? 1 : -1) + enabled.length) % enabled.length;
      enabled[nextIndex].focus();
    }
  });
  for (const item of menuActions) {
    item.addEventListener("click", () => {
      if (item.disabled) return;
      closeMenu(true);
      element<HTMLButtonElement>(`#${item.dataset.action}`).click();
    });
  }
  document.addEventListener("pointerdown", (event) => {
    if (!(event.target instanceof Node) || !menuButton.parentElement?.contains(event.target)) closeMenu();
  });
  document.addEventListener("focusin", (event) => {
    if (!(event.target instanceof Node) || !menuButton.parentElement?.contains(event.target)) closeMenu();
  });
}

function display(snapshot: Snapshot, applyPreferences: boolean): void {
  current = snapshot;
  for (const source of sources) {
    const name = snapshot[source];
    element<HTMLElement>(`#${source}-name`).textContent = name ?? "No file selected";
    const bytes = snapshot.sizes[source];
    const size = element<HTMLElement>(`#${source}-size`);
    size.textContent = bytes == null ? "" : formatSize(bytes);
    size.hidden = bytes == null;
    const state = element<HTMLElement>(`#${source}-state`);
    state.textContent = "Selected";
    state.hidden = name === null;
    state.classList.toggle("selected", name !== null);
    element<HTMLButtonElement>(`#choose-${source}`).textContent =
      `${name ? "Replace" : "Choose"} ${source === "html" ? "HTML / ZIP" : source.toUpperCase()}`;
  }
  if (snapshot.preview) {
    preview.src = snapshot.preview;
  } else {
    preview.removeAttribute("src");
  }
  preview.hidden = !snapshot.preview;
  placeholder.toggleAttribute("hidden", !!snapshot.preview);
  if (applyPreferences) {
    pdfViewer.value = snapshot.preferences.pdf_viewer;
    htmlViewer.value = snapshot.preferences.html_viewer;
    const saved = snapshot.preferences.settings;
    for (const input of modeInputs) input.checked = input.value === saved.mode;
    lastCustom = { quality: saved.quality, max_edge: saved.max_edge, compress_pdf: saved.compress_pdf };
    quality.value = String(saved.quality);
    maxEdge.value = String(saved.max_edge);
    compressPdf.checked = saved.compress_pdf;
    showMode();
  }
  invalidateEstimate();
}

function invalidateEstimate(): void {
  revision++;
  estimatedRevision = -1;
  if (estimateTimer !== undefined) clearTimeout(estimateTimer);
  estimateTimer = undefined;
  estimateTotal.textContent = "—";
  estimateTotal.removeAttribute("title");
  breakdown.hidden = true;
  retryEstimate.hidden = true;
  estimateStatus.classList.remove("error");
  if (settings() === null) {
    estimateStatus.textContent = "Enter valid whole numbers for quality and dimensions.";
    estimateStatus.classList.add("error");
  } else if (!completeSources()) {
    estimateStatus.textContent = "Select all three files to estimate.";
  } else {
    estimateStatus.textContent = "Estimate pending…";
    scheduleEstimate();
  }
  updateControls();
}

function scheduleEstimate(): void {
  if (busy || estimating || estimatedRevision === revision || !completeSources() || settings() === null) return;
  if (estimateTimer !== undefined) clearTimeout(estimateTimer);
  estimateTimer = setTimeout(() => {
    estimateTimer = undefined;
    void calculateEstimate();
  }, 250);
}

async function calculateEstimate(): Promise<void> {
  const selected = settings();
  if (busy || estimating || !completeSources() || selected === null) return;
  const requestedRevision = revision;
  estimating = true;
  estimateStatus.textContent = "Preparing size estimate…";
  try {
    const result = await invoke<SizeEstimate>("estimate_export", { settings: selected });
    if (requestedRevision !== revision) return;
    estimateTotal.textContent = formatSize(result.total_bytes);
    estimateTotal.title = `${result.total_bytes.toLocaleString()} bytes`;
    for (const [id, bytes] of [
      ["jpeg", result.jpeg_bytes], ["pdf", result.pdf_bytes],
      ["html", result.html_bytes], ["overhead", result.overhead_bytes],
    ] as const) {
      const part = element<HTMLElement>(`#estimate-${id}`);
      part.textContent = formatSize(bytes);
      part.title = `${bytes.toLocaleString()} bytes`;
    }
    estimatedRevision = requestedRevision;
    breakdown.hidden = false;
    estimateStatus.textContent = "Ready to export.";
  } catch (error: unknown) {
    if (requestedRevision !== revision) return;
    estimateStatus.textContent = `Estimate failed: ${error instanceof Error ? error.message : String(error)}`;
    estimateStatus.classList.add("error");
    retryEstimate.hidden = false;
  } finally {
    estimating = false;
    updateControls();
    if (requestedRevision !== revision) scheduleEstimate();
  }
}

function message(value: string, error = false): void {
  status.textContent = value;
  status.classList.toggle("error", error);
}

function rebuildAction(): RebuildAction {
  if (rebuildSource?.kind === "standalone") return "copy";
  return rebuildActions.find((input) => input.checked)?.value === "replace" ? "replace" : "copy";
}

function rebuildMessage(value: string, error = false): void {
  rebuildStatus.textContent = value;
  rebuildStatus.classList.toggle("error", error);
}

function updateRebuild(): void {
  const action = rebuildAction();
  const standalone = rebuildSource?.kind === "standalone";
  const format = rebuildFormat.value as Source;
  const sameFormat = rebuildSource?.format === format;
  const extensions: Record<Source, string> = { jpeg: ".jpg", pdf: ".pdf", html: ".html" };
  const stem = rebuildSource?.name.replace(/\.[^.]*$/, "") ?? "";
  element<HTMLElement>("#rebuild-name-label").textContent = action === "copy" ? "Suggested name" : "New name";
  element<HTMLElement>("#rebuild-new-name").textContent = standalone && format === "jpeg" ? `${stem}.jpg or ${stem}-pages folder` : stem + (action === "copy" && sameFormat ? "-copy" : "") + extensions[format];
  rebuildFields.disabled = rebuildPending;
  rebuildCancel.disabled = rebuildPending;
  rebuildSubmit.disabled = rebuildPending || !rebuildSource || (action === "replace" && sameFormat);
  rebuildSubmit.textContent = rebuildPending ? "Working…" : standalone ? "Convert" : action === "copy" ? "Create copy" : "Replace original";
  if (!rebuildPending) {
    rebuildMessage(standalone ? (format === "jpeg" ? "For multiple pages, choose a parent folder for the new JPG folder." : "The converted file will be saved as a new output.")
      : action === "replace" && sameFormat
      ? "Choose a different format to replace the original."
      : action === "replace"
        ? "The original filename will change. You will be asked to confirm."
        : "The original will remain unchanged.");
  }
}

function showRebuild(source: RebuildSource): void {
  rebuildSource = source;
  element<HTMLElement>("#rebuild-name").textContent = source.name;
  element<HTMLElement>("#rebuild-size").textContent = formatSize(source.bytes);
  rebuildFormat.value = source.format === "jpeg" ? "pdf" : "jpeg";
  const standalone = source.kind === "standalone";
  for (const option of Array.from(rebuildFormat.options)) {
    option.hidden = option.disabled = standalone && option.value === source.format;
  }
  element<HTMLElement>(".rebuild-actions").hidden = standalone;
  element<HTMLElement>("#rebuild-help").textContent = standalone
    ? "Choose a different format to convert this file."
    : "Choose JPG, PDF or HTML for this PolyMe file. Only the extension changes. All three views stay in the file.";
  for (const input of rebuildActions) input.checked = input.value === "copy";
  updateRebuild();
  rebuildDialog.showModal();
  rebuildFormat.focus();
}

rebuild.addEventListener("click", () => {
  const previousStatus = status.textContent ?? "";
  const previousError = status.classList.contains("error");
  void run("Choosing a JPG, PDF or HTML file…", async () => {
    const source = await invoke<RebuildSource | null>("pick_rebuild_source");
    if (source) showRebuild(source);
    message(source ? previousStatus : "Selection canceled.", source ? previousError : false);
  });
});

rebuildFormat.addEventListener("change", updateRebuild);
for (const input of rebuildActions) input.addEventListener("change", updateRebuild);
rebuildCancel.addEventListener("click", () => {
  if (!rebuildPending) rebuildDialog.close();
});
rebuildDialog.addEventListener("cancel", (event) => {
  if (rebuildPending) event.preventDefault();
});
rebuildDialog.addEventListener("close", () => {
  rebuildSource = null;
  rebuild.focus();
});
rebuildSubmit.addEventListener("click", () => {
  if (rebuildPending || !rebuildSource) return;
  const format = rebuildFormat.value as Source;
  const action = rebuildAction();
  if ((action === "replace" || rebuildSource.kind === "standalone") && format === rebuildSource.format) return;
  const standalone = rebuildSource.kind === "standalone";
  rebuildPending = true;
  updateRebuild();
  rebuildMessage(standalone ? "Preparing conversion…" : "Waiting for the native dialog…");
  void (async () => {
    try {
      const path = await invoke<string | null>("rebuild_file", { format, action });
      if (path) {
        rebuildPending = false;
        rebuildDialog.close();
        message(standalone ? `Converted to ${path}` : action === "copy" ? `Copy exported to ${path}` : `File renamed to ${path}`);
      } else {
        rebuildPending = false;
        updateRebuild();
        rebuildMessage("Canceled. No changes were made.");
        rebuildSubmit.focus();
      }
    } catch (error: unknown) {
      rebuildPending = false;
      updateRebuild();
      rebuildMessage(error instanceof Error ? error.message : String(error), true);
      rebuildSubmit.focus();
    }
  })();
});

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
    scheduleEstimate();
  }
}

function initialize(): void {
  void run("Loading workspace…", async () => {
    try {
      display(await invoke<Snapshot>("initial"), true);
      retry.hidden = true;
      message(current?.notice ?? "Workspace ready.");
      startOnboarding();
    } catch (error: unknown) {
      workspaceShell.hidden = false;
      retry.hidden = false;
      throw error;
    }
  });
}

for (const source of sources) {
  element<HTMLButtonElement>(`#choose-${source}`).addEventListener("click", () => {
    void run(`Choosing ${source.toUpperCase()}…`, async () => {
      const result = await invoke<Snapshot | null>(importCommands[source]);
      if (result) display(result, false);
      message(result ? `${source.toUpperCase()} selected.` : "Selection canceled.");
    });
  });
}

open.addEventListener("click", () => {
  void run("Opening file…", async () => {
    const result = await invoke<Snapshot | null>("open_file");
    if (result?.opened_format) {
      hasCombinedFile = true;
      exportFormat.value = result.opened_format;
      for (const input of modeInputs) input.checked = input.value === "preserve";
      showMode();
    }
    if (result) display(result, false);
    message(result ? (result.notice ?? "File opened.") : "Open canceled.");
  });
});

function chooseSaveIntent(): Promise<"copy" | "replace" | null> {
  return new Promise((resolve) => {
    saveChoice.returnValue = "cancel";
    saveChoice.addEventListener("close", () => {
      const choice = saveChoice.returnValue;
      resolve(choice === "copy" || choice === "replace" ? choice : null);
    }, { once: true });
    saveChoice.showModal();
  });
}

for (const selector of ["#save", "#export"]) {
  element<HTMLButtonElement>(selector).addEventListener("click", () => {
    if (exportButton.disabled) return;
    void run("Saving file…", async () => {
      const saveIntent = selector === "#save" && hasCombinedFile ? await chooseSaveIntent() : undefined;
      if (saveIntent === null) {
        message("Save canceled.");
        return;
      }
      const path = await invoke<string | null>("export_project", {
        preferences: preferences(), format: exportFormat.value, saveIntent,
      });
      if (path) {
        hasCombinedFile = true;
        const extension = path.split(".").pop()?.toLowerCase();
        if (extension === "jpg" || extension === "jpeg") exportFormat.value = "jpeg";
        else if (extension === "pdf") exportFormat.value = "pdf";
        else if (extension === "html" || extension === "htm") exportFormat.value = "html";
      }
      message(path ? `File saved to ${path}` : "Save canceled.");
    });
  });
}

retry.addEventListener("click", initialize);
for (const input of modeInputs) {
  input.addEventListener("change", () => {
    showMode();
    invalidateEstimate();
  });
}
for (const input of [quality, maxEdge, compressPdf]) {
  input.addEventListener("input", () => invalidateEstimate());
}
retryEstimate.addEventListener("click", invalidateEstimate);
setupFileMenu();
setupTutorial();
showMode();
initialize();
