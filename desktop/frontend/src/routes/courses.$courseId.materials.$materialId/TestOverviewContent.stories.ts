import type { Meta, StoryObj } from "storybook-solidjs-vite";
import { testOverview } from "../../../.storybook/fixtures";
import TestOverviewContent from "./TestOverviewContent";

const meta = {
  title: "Content/TestOverviewContent",
  component: TestOverviewContent,
  args: { overview: testOverview, archived: false },
} satisfies Meta<typeof TestOverviewContent>;

export default meta;
type Story = StoryObj<typeof meta>;

export const NotStarted: Story = {};
export const ArchivedCompleted: Story = {
  args: {
    archived: true,
    overview: {
      status: "completed",
      questionCount: 12,
      maximumScore: 100,
      remainingAttempts: 0,
      retrievedAt: "2026-10-01T01:00:00Z",
    },
  },
};
export const MissingMetadata: Story = {
  args: { overview: { status: "unknown" } },
};
