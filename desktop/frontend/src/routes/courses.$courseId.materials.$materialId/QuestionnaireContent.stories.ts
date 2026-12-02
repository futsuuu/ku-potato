import type { Meta, StoryObj } from "storybook-solidjs-vite";
import { questionnaire } from "../../../.storybook/fixtures";
import QuestionnaireContent from "./QuestionnaireContent";

const meta = {
  title: "Content/QuestionnaireContent",
  component: QuestionnaireContent,
  args: { questionnaire, archived: false },
} satisfies Meta<typeof QuestionnaireContent>;

export default meta;
type Story = StoryObj<typeof meta>;

export const WithQuestions: Story = {};
export const WithoutQuestions: Story = {
  args: { questionnaire: { status: "unknown", correctionMode: "unknown", questions: [] } },
};
export const ArchivedAnswered: Story = {
  args: {
    archived: true,
    questionnaire: {
      status: "answered",
      anonymous: true,
      correctionMode: "not-allowed",
      questions: questionnaire.questions,
      retrievedAt: "2026-10-01T01:00:00Z",
    },
  },
};
