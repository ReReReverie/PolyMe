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

  constructor(
    private profile: Profile | null,
    private pick: (slot: Slot) => Promise<T | null>,
    private accept: (snapshot: T) => void,
    private changed: () => void,
    private schedule: (callback: () => void, delay: number) => void = (callback, delay) => { setTimeout(callback, delay); },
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
    if (firstTime) {
      this.go("welcome");
      this.schedule(() => {
        this.go("overview");
        this.schedule(() => this.go("jpeg"), 2000);
      }, 2000);
    } else {
      this.enterEditor("skip");
    }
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
      } else if ((slot !== "jpeg" && !snapshot.jpeg) || (slot === "html" && !snapshot.pdf)) {
        this.error = "A previously selected file is missing. Close and reopen PolyMe to select your files again.";
      } else {
        this.accept(snapshot);
        if (slot === "jpeg") this.go("pdf");
        else if (slot === "pdf") this.go("html");
        else this.enterEditor("finish");
      }
    } catch (error: unknown) {
      this.error = `Could not import: ${error instanceof Error ? error.message : String(error)}. Choose another file and try again.`;
    } finally {
      this.pending = false;
      this.changed();
    }
  }
}
