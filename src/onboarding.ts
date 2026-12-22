export type Slot = "jpeg" | "pdf" | "html";
export type Step = "question" | "welcome" | "overview" | Slot | "editor";
export type Decision = "skip" | "finish";

export interface Profile {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

const profileKey = "polyme.onboarding.v1";

export class Onboarding<T extends Record<Slot, string | null>> {
  step: Step;
  pending = false;
  error = "";
  selected: Record<Slot, string | null> = { jpeg: null, pdf: null, html: null };

  constructor(
    private profile: Profile | null,
    private pick: (slot: Slot) => Promise<T | null>,
    private accept: (snapshot: T) => void,
    private changed: () => void,
  ) {
    let decision: string | null = null;
    try { decision = profile?.getItem(profileKey) ?? null; } catch { /* Storage may be unavailable. */ }
    this.step = decision === "skip" || decision === "finish" ? "editor" : "question";
  }

  private go(step: Step): void {
    this.step = step;
    this.error = "";
    this.changed();
  }

  private enterEditor(decision: Decision): void {
    try { this.profile?.setItem(profileKey, decision); } catch { /* Continue without persistence. */ }
    this.go("editor");
  }

  answer(firstTime: boolean): void {
    if (this.pending || this.step !== "question") return;
    if (firstTime) this.go("welcome");
    else this.enterEditor("skip");
  }

  next(): void {
    if (this.pending) return;
    switch (this.step) {
      case "welcome": this.go("overview"); break;
      case "overview": this.go("jpeg"); break;
      case "jpeg": if (this.selected.jpeg) this.go("pdf"); break;
      case "pdf": if (this.selected.pdf) this.go("html"); break;
      case "html": if (this.selected.jpeg && this.selected.pdf && this.selected.html) this.enterEditor("finish"); break;
    }
  }

  back(): void {
    if (this.pending) return;
    const previous: Partial<Record<Step, Step>> = {
      welcome: "question", overview: "welcome", jpeg: "overview", pdf: "jpeg", html: "pdf",
    };
    const step = previous[this.step];
    if (step) this.go(step);
  }

  async choose(): Promise<void> {
    const slot = this.step;
    if (this.pending || (slot !== "jpeg" && slot !== "pdf" && slot !== "html")) return;
    this.pending = true;
    this.error = "";
    this.changed();
    try {
      const snapshot = await this.pick(slot);
      if (!snapshot) {
        this.error = "Selection canceled. Choose a file to continue.";
      } else if (!snapshot[slot]) {
        this.error = "No valid file was selected. Choose a valid file to continue.";
      } else {
        this.accept(snapshot);
        this.selected[slot] = snapshot[slot];
      }
    } catch (error: unknown) {
      this.error = `Could not import: ${error instanceof Error ? error.message : String(error)}. Choose another file and try again.`;
    } finally {
      this.pending = false;
      this.changed();
    }
  }
}
