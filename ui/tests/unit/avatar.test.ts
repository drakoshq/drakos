import { describe, expect, it } from "vitest";
import { initials } from "../../src/components/Avatar";

describe("initials", () => {
  it("takes the first and last words", () => {
    expect(initials("Alex")).toBe("A");
    expect(initials("alex morgan")).toBe("AM");
    expect(initials("  Alex  de  Morgan ")).toBe("AM");
    expect(initials("")).toBe("");
  });

  it("keeps characters outside the BMP whole", () => {
    expect(initials("𠮷田")).toBe("𠮷");
    expect(initials("𠮷田 太郎")).toBe("𠮷太");
  });
});
