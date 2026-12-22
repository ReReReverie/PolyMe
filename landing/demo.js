const steps = [
  { title: "Start with the photo", description: "Pick JPEG to add the coastal photograph.", action: "Choose JPEG" },
  { title: "Add the résumé", description: "Pick PDF to add the static résumé.", action: "Choose PDF" },
  { title: "Bring in the website", description: "Pick HTML to add the self-contained page.", action: "Choose HTML" },
  { title: "Choose the first view", description: "Set Export format, then select Export file to combine the sources.", action: "Export file" },
  { title: "Save the combined file", description: "Review the filename in Save As, then save your file.", action: "Save" },
  { title: "One file, three views", description: "Try the Change format tabs. In PolyMe, choose Change format, then Create a copy. The suffix selects a viewer that reads its own part. All three contents stay in the combined file.", action: "Replay" }
];

const byId = (id) => document.getElementById(id);
const tabs = Array.from(document.querySelectorAll('[role="tab"]'));
const format = byId("export-format");
const previous = byId("previous-step");
const next = byId("next-step");
const visual = byId("source-visual");
const progress = Array.from(document.querySelectorAll(".tour-progress i"));
const sourcePanels = ["panel-jpg", "panel-pdf", "panel-html"];
let step = 0;

function selectFormat(index, moveFocus = false) {
  const selected = tabs[index];
  if (!selected) return;
  tabs.forEach((tab) => {
    const active = tab === selected;
    tab.setAttribute("aria-selected", String(active));
    tab.tabIndex = active ? 0 : -1;
    byId(tab.getAttribute("aria-controls")).hidden = !active;
  });
  byId("extension").textContent = "." + selected.dataset.format;
  if (moveFocus) selected.focus();
}

function render() {
  const current = steps[step];
  byId("step-count").textContent = "Scene " + (step + 1) + " of " + steps.length;
  byId("step-title").textContent = current.title;
  byId("step-description").textContent = current.description;
  progress.forEach((segment, index) => segment.classList.toggle("is-complete", index <= step));
  visual.hidden = step > 2;
  visual.replaceChildren();
  if (step < 3) {
    const content = byId(sourcePanels[step]).firstElementChild.cloneNode(true);
    visual.append(content);
  }
  byId("export-visual").hidden = step !== 3;
  byId("save-preview").hidden = step !== 4;
  byId("final-preview").hidden = step !== 5;
  document.querySelectorAll(".sample-extension").forEach((suffix) => {
    suffix.textContent = "." + format.value;
  });
  previous.disabled = step === 0;
  next.textContent = current.action;
  if (step === 5) selectFormat(tabs.findIndex((tab) => tab.dataset.format === format.value));
  byId("tour-status").textContent = "Scene " + (step + 1) + " of " + steps.length + ": " + current.title;
}

function focusSceneControl() {
  if (step === 3) format.focus();
  if (step === 5) tabs.find((tab) => tab.getAttribute("aria-selected") === "true").focus();
}

format.addEventListener("change", () => {
  document.querySelectorAll(".sample-extension").forEach((suffix) => {
    suffix.textContent = "." + format.value;
  });
});

previous.addEventListener("click", () => {
  if (step > 0) {
    step--;
    render();
    if (step === 0) next.focus({ preventScroll: true });
    if (step === 3) focusSceneControl();
  }
});
next.addEventListener("click", () => {
  if (step === steps.length - 1) {
    step = 0;
    format.value = "jpg";
  } else {
    step++;
  }
  render();
  focusSceneControl();
});
tabs.forEach((tab, index) => {
  tab.addEventListener("click", () => selectFormat(index));
  tab.addEventListener("keydown", (event) => {
    let target;
    switch (event.key) {
      case "ArrowRight": target = (index + 1) % tabs.length; break;
      case "ArrowLeft": target = (index + tabs.length - 1) % tabs.length; break;
      case "Home": target = 0; break;
      case "End": target = tabs.length - 1; break;
      default: return;
    }
    event.preventDefault();
    selectFormat(target, true);
  });
});

render();
byId("walkthrough").hidden = false;
