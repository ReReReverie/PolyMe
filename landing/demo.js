const steps = [
  { title: "Choose JPEG", description: "Add the photo for your portfolio.", action: "Choose JPEG" },
  { title: "Choose PDF", description: "Add your résumé as a static PDF.", action: "Choose PDF" },
  { title: "Choose HTML", description: "Add a self-contained HTML page for your portfolio.", action: "Choose HTML" },
  { title: "Export format", description: "Choose the extension for your combined file, then select Export file.", action: "Export file" },
  { title: "Save As", description: "Export file opens Save As. Review the filename and save the combined file.", action: "Save" },
  { title: "One file, three views", description: "Try the JPG, PDF and HTML tabs. The intact PolyMe file carries the photo, résumé and page together. In PolyMe, use Change format and Create a copy to switch the saved file's view. Its suffix selects the viewer, which reads its part.", action: "Replay" }
];

const byId = (id) => document.getElementById(id);
const tabs = Array.from(document.querySelectorAll('[role="tab"]'));
const format = byId("export-format");
const previous = byId("previous-step");
const next = byId("next-step");
const filenames = ["photo.jpg", "resume.pdf", "index.html"];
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
  byId("extension").textContent = `.${selected.dataset.format}`;
  if (moveFocus) selected.focus();
}

function render(moveFocus = true) {
  const current = steps[step];
  byId("step-count").textContent = `Step ${step + 1} of ${steps.length}`;
  byId("step-title").textContent = current.title;
  byId("step-description").textContent = current.description;
  ["jpeg", "pdf", "html"].forEach((source, index) => {
    byId(`source-${source}`).textContent = step > index ? filenames[index] : "Waiting";
  });
  byId("format-control").hidden = step !== 3;
  byId("save-preview").hidden = step !== 4;
  byId("final-preview").hidden = step !== 5;
  document.querySelector(".sample-extension").textContent = `.${format.value}`;
  previous.disabled = step === 0;
  next.textContent = current.action;
  if (step === 5) selectFormat(tabs.findIndex((tab) => tab.dataset.format === format.value));
  if (moveFocus) byId("step-title").focus();
}

previous.addEventListener("click", () => {
  if (step > 0) {
    step--;
    render();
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
});
tabs.forEach((tab, index) => {
  tab.addEventListener("click", () => selectFormat(index));
  tab.addEventListener("keydown", (event) => {
    let target;
    switch (event.key) {
      case "ArrowRight": target = (index + 1) % tabs.length; break;
      case "ArrowLeft": target = (index - 1 + tabs.length) % tabs.length; break;
      case "Home": target = 0; break;
      case "End": target = tabs.length - 1; break;
      default: return;
    }
    event.preventDefault();
    selectFormat(target, true);
  });
});

render(false);
byId("walkthrough").hidden = false;
