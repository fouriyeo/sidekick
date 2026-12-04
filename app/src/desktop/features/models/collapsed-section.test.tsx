import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { CollapsedSection } from "./collapsed-section";

afterEach(cleanup);

describe("CollapsedSection 可折叠分组", () => {
  it("默认收起不渲染内容，点击展开/再收起", () => {
    render(
      <CollapsedSection title="连接与模型" meta="已配置">
        <p>内部内容</p>
      </CollapsedSection>,
    );
    expect(screen.queryByText("内部内容")).toBeNull();
    expect(screen.getByText("已配置")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /连接与模型/ }));
    expect(screen.getByText("内部内容")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /连接与模型/ }));
    expect(screen.queryByText("内部内容")).toBeNull();
  });

  it("defaultOpen 时直接渲染内容", () => {
    render(
      <CollapsedSection title="语音用量" defaultOpen>
        <p>内部内容</p>
      </CollapsedSection>,
    );
    expect(screen.getByText("内部内容")).toBeInTheDocument();
  });
});
