import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SegmentedControl } from "./segmented-control";

afterEach(cleanup);

const OPTIONS = [
  { value: "clean", label: "只纠错" },
  { value: "smooth", label: "通顺" },
  { value: "draft", label: "成稿" },
  { value: "bullets", label: "分条" },
  { value: "prompt", label: "Prompt" },
] as const;

describe("SegmentedControl", () => {
  it("轨道宽度随内容自适应：等分格以 max-content 为下限，容器有 max-content 最小宽", () => {
    const { container } = render(
      <SegmentedControl label="整理方案" value="prompt" options={OPTIONS} onChange={() => {}} />,
    );
    const track = container.querySelector('[data-slot="segmented"]');
    expect(track).not.toBeNull();
    // 固定宽度调用方也无法把格子压到标签以下（pitfalls §27）。
    expect((track as HTMLElement).style.gridTemplateColumns).toBe(
      "repeat(5, minmax(max-content, 1fr))",
    );
    expect((track as HTMLElement).className).toContain("min-w-max");
  });

  it("选项数量变化时网格列数跟着变", () => {
    const { container } = render(
      <SegmentedControl
        label="视角"
        value="week"
        options={OPTIONS.slice(0, 2)}
        onChange={() => {}}
      />,
    );
    const track = container.querySelector('[data-slot="segmented"]') as HTMLElement;
    expect(track.style.gridTemplateColumns).toBe("repeat(2, minmax(max-content, 1fr))");
  });

  it("点击选项回调值，选中语义走 aria-pressed", () => {
    const onChange = vi.fn();
    render(
      <SegmentedControl label="整理方案" value="smooth" options={OPTIONS} onChange={onChange} />,
    );
    expect(screen.getByRole("button", { name: "通顺" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Prompt" }));
    expect(onChange).toHaveBeenCalledWith("prompt");
  });
});
