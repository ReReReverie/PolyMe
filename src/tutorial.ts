interface Step {
  title: string;
  text: string;
  target: string;
}

const steps: Step[] = [
  {
    title: "Change format",
    text: "Choose Change format and select a JPG, PDF or HTML file. Combined PolyMe files keep all three views. Standalone files are converted to the chosen format.",
    target: "#rebuild",
  },
  {
    title: "Save the result",
    text: "Create a copy keeps a combined file unchanged. Replace original asks for confirmation before renaming it. Standalone conversion preserves the original. Multi-page JPG output goes into a new folder.",
    target: "#rebuild",
  },
  {
    title: "Choose a JPEG",
    text: "Choose JPEG to add an image, or use Change contents to load a standalone JPG. Replace JPEG changes only the image. Its preview and size appear here.",
    target: "#choose-jpeg",
  },
  {
    title: "Choose a PDF",
    text: "Select a static PDF, such as a résumé. Replace PDF swaps the document without changing the image or web page. Change contents can also load a standalone PDF.",
    target: "#choose-pdf",
  },
  {
    title: "Choose an HTML page",
    text: "Choose HTML / ZIP to add an offline page or a ZIP containing index.html, local CSS and images. The result must fit the 8 MiB HTML limit. Replacing it changes only the HTML slot.",
    target: "#choose-html",
  },
  {
    title: "Save and change contents",
    text: "Change contents loads all three parts of a combined PolyMe file for editing, or replaces the matching slot with a standalone JPG, PDF or HTML file. Save file writes a combined file when all three parts are ready. For an opened file, choose Create a copy or Replace original. There is no autosave.",
    target: ".workspace-actions",
  },
  {
    title: "Set export quality",
    text: "Preserve quality keeps the original JPEG. Optimize tries a smaller result. Custom lets you set JPEG quality, maximum dimensions and lossless PDF compression.",
    target: ".mode-field",
  },
  {
    title: "Viewer preferences",
    text: "Expand Viewer preferences to choose PDF and HTML viewers independently for this session. Test compatibility in your chosen viewers.",
    target: ".viewers summary",
  },
  {
    title: "Review the size",
    text: "Once all sources are selected, the estimate shows the prepared file size and its parts. Changing quality updates the estimate. Retry if preparation fails.",
    target: ".estimate",
  },
  {
    title: "Export one file",
    text: "Choose JPEG, PDF or HTML under Export format, then select Export file or Save file. Save As lets you edit the name. To replace a tracked original, confirm its path. The file retains all three views regardless of its extension.",
    target: "#export",
  },
];

export function setupTutorial(): void {
  function find<T extends Element>(selector: string): T {
    const result = document.querySelector<T>(selector);
    if (!result) throw new Error(`Missing tutorial element: ${selector}`);
    return result;
  }

  const start = find<HTMLButtonElement>("#tutorial-start");
  const dialog = find<HTMLDialogElement>("#tutorial-dialog");
  const panel = find<HTMLElement>(".tutorial-panel");
  const title = find<HTMLElement>("#tutorial-title");
  const text = find<HTMLElement>("#tutorial-text");
  const progress = find<HTMLElement>("#tutorial-progress");
  const announcement = find<HTMLElement>("#tutorial-announcement");
  const back = find<HTMLButtonElement>("#tutorial-back");
  const next = find<HTMLButtonElement>("#tutorial-next");
  const close = find<HTMLButtonElement>("#tutorial-close");
  let index = 0;
  let highlighted: HTMLElement | null = null;
  let previousFocus: HTMLElement | null = null;
  let scroll = { x: 0, y: 0 };

  function positionPanel(): void {
    if (!dialog.open || !highlighted) return;
    const target = highlighted.getBoundingClientRect();
    const box = panel.getBoundingClientRect();
    const gap = 14;
    const width = window.innerWidth;
    const height = window.innerHeight;
    const clamp = (value: number, max: number) => Math.max(gap, Math.min(value, max - gap));
    const x = clamp(target.left, width - box.width);
    const y = clamp(target.top, height - box.height);
    const candidates = [
      { left: x, top: target.bottom + gap },
      { left: x, top: target.top - box.height - gap },
      { left: target.right + gap, top: y },
      { left: target.left - box.width - gap, top: y },
    ];
    const fits = ({ left, top }: { left: number; top: number }) =>
      left >= gap && top >= gap && left + box.width <= width - gap &&
      top + box.height <= height - gap &&
      (left >= target.right + gap || left + box.width <= target.left - gap ||
        top >= target.bottom + gap || top + box.height <= target.top - gap);
    const placement = candidates.find(fits);
    if (placement) {
      panel.style.left = `${placement.left}px`;
      panel.style.top = `${placement.top}px`;
      return;
    }

    // On small screens, reserve the lower part for the panel and scroll the target above it.
    const top = Math.max(gap, height - box.height - gap);
    panel.style.left = `${Math.max(gap, (width - box.width) / 2)}px`;
    panel.style.top = `${top}px`;
    if (target.bottom + gap > top || target.top < gap) {
      window.scrollBy(0, target.top - gap);
    }
  }

  function render(): void {
    highlighted?.classList.remove("tutorial-target");
    const step = steps[index];
    highlighted = find<HTMLElement>(step.target);
    highlighted.classList.add("tutorial-target");
    title.textContent = step.title;
    text.textContent = step.text;
    progress.textContent = `Step ${index + 1} of ${steps.length}`;
    announcement.textContent = progress.textContent;
    back.disabled = index === 0;
    next.textContent = index === steps.length - 1 ? "Finish" : "Next";
    panel.scrollTop = 0;
    highlighted.scrollIntoView({ block: "center", inline: "nearest" });
    positionPanel();
  }

  function advance(): void {
    if (index === steps.length - 1) {
      dialog.close();
    } else {
      index++;
      render();
    }
  }

  function retreat(): void {
    if (index === 0) return;
    index--;
    render();
    if (back.disabled) next.focus();
  }

  start.addEventListener("click", () => {
    if (dialog.open) return;
    previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : start;
    scroll = { x: window.scrollX, y: window.scrollY };
    index = 0;
    // Preserve the space occupied by a classic scrollbar while scrolling is locked.
    document.documentElement.classList.toggle("tutorial-scrollbar", window.innerWidth > document.documentElement.clientWidth);
    document.documentElement.classList.add("tutorial-open");
    dialog.showModal();
    render();
    next.focus();
  });
  next.addEventListener("click", advance);
  back.addEventListener("click", retreat);
  close.addEventListener("click", () => dialog.close());
  dialog.addEventListener("keydown", (event) => {
    if (event.key === "ArrowRight") {
      event.preventDefault();
      advance();
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      retreat();
    }
  });
  dialog.addEventListener("close", () => {
    highlighted?.classList.remove("tutorial-target");
    highlighted = null;
    document.documentElement.classList.remove("tutorial-open", "tutorial-scrollbar");
    previousFocus?.focus({ preventScroll: true });
    window.scrollTo(scroll.x, scroll.y);
  });
  window.addEventListener("resize", () => {
    if (!dialog.open || !highlighted) return;
    highlighted.scrollIntoView({ block: "center", inline: "nearest" });
    positionPanel();
  });
}
