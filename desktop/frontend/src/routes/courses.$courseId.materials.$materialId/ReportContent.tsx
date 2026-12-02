import type { Schema } from "../../api";
import { formatDate, reportStatuses } from "../../format";
import LmsHtmlContent from "../../components/LmsHtmlContent";
import DetailRetrievalNote from "./DetailRetrievalNote";

export default function ReportContent(props: { report: Schema["Report"]; archived: boolean }) {
  return (
    <section class="material-detail-section">
      <h2 class="section-heading">課題内容</h2>
      <DetailRetrievalNote archived={props.archived} retrievedAt={props.report.retrievedAt} />
      <LmsHtmlContent
        html={props.report.promptHtml ?? ""}
        kind="report"
        fallback={<p class="no-content">課題文はありません。</p>}
      />
      <dl class="material-detail-facts">
        <dt>提出状況</dt>
        <dd>{reportStatuses[props.report.status]}</dd>
        <dt>提出期間</dt>
        <dd class="tnum">
          {props.report.submissionPeriodKind === "unlisted"
            ? "指定なし"
            : props.report.submissionPeriodKind === "at"
              ? `${props.report.submissionStartsAt ? formatDate(props.report.submissionStartsAt) : "開始日時の指定なし"} ～ ${props.report.submissionDueAt ? formatDate(props.report.submissionDueAt) : "締切の指定なし"}`
              : "不明"}
        </dd>
      </dl>
    </section>
  );
}
