import type { Schema } from "./api";

export const materialTypes: Record<Schema["Material"]["type"], string> = {
  material: "資料",
  report: "レポート",
  test: "テスト",
  questionnaire: "アンケート",
  "e-learning": "eラーニング",
  board: "掲示板",
  feedback: "フィードバック",
  unknown: "不明",
};
export const reportStatuses: Record<Schema["ReportStatus"], string> = {
  unviewed: "未閲覧",
  unsubmitted: "未提出",
  submitted: "提出済み",
  "resubmission-required": "再提出が必要",
  evaluated: "評価済み",
  unknown: "不明",
};
export const testStatuses: Record<Schema["TestStatus"], string> = {
  "not-started": "未実施",
  "in-progress": "実施中",
  completed: "実施済み",
  unknown: "不明",
};
export const questionnaireStatuses: Record<Schema["QuestionnaireStatus"], string> = {
  unanswered: "未回答",
  answered: "回答済み",
  unknown: "不明",
};

export function hasMaterialDetail(type: Schema["Material"]["type"]) {
  return type === "material" || type === "report" || type === "test" || type === "questionnaire";
}

export function formatDate(value: string | null | undefined) {
  if (value == null) return "不明";
  const date = new Date(value);
  return Number.isNaN(date.getTime())
    ? "不明"
    : new Intl.DateTimeFormat("ja-JP", {
        timeZone: "Asia/Tokyo",
        dateStyle: "medium",
        ...(/^\d{4}-\d{2}-\d{2}$/.test(value) ? {} : { timeStyle: "short" as const }),
      }).format(date);
}
export function formatDeadline(material: Schema["Material"]) {
  switch (material.publicationDeadlineKind) {
    case "at":
      return formatDate(material.publicationDeadlineAt);
    case "unlisted":
      return "期限なし";
    case "closed":
      return "公開終了";
    case "unknown":
      return "不明";
  }
}
function deadlineTimestamp(material: Schema["Material"]) {
  return material.publicationDeadlineKind === "at"
    ? Date.parse(material.publicationDeadlineAt)
    : Number.NaN;
}
export function upcoming(assignments: Schema["Assignment"][], now: number) {
  return assignments
    .filter((value) => !value.material.archived && deadlineTimestamp(value.material) > now)
    .sort((a, b) => deadlineTimestamp(a.material) - deadlineTimestamp(b.material));
}
export const stages: Record<Schema["Progress"]["stage"], string> = {
  waiting: "処理待ち",
  authenticating: "認証中",
  registering: "認証デバイスを登録中",
  "fetching-courses": "講義を取得中",
  "fetching-materials": "教材を取得中",
  "fetching-material-detail": "教材の詳細を取得中",
  "fetching-resources": "資料を取得中",
  downloading: "ダウンロード中",
  saving: "保存中",
  completed: "完了",
};
