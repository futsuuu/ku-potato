import { createEffect, For, Match, Show, Switch } from "solid-js";
import { useParams } from "@solidjs/router";
import type { Result, Sync } from "../../api";
import { createOperation } from "../../operation";
import { coursePath, decodeRouteParam, useWorkspace } from "../../workspace";
import MaterialInfo from "../../components/MaterialInfo";
import MaterialIcon from "../../components/MaterialIcon";
import ResourceRow from "./ResourceRow";
import PageHeader from "../../components/PageHeader";
import HoverList from "../../components/HoverList";
import Progress from "../../components/Progress";
import ReportContent from "./ReportContent";
import TestOverviewContent from "./TestOverviewContent";
import QuestionnaireContent from "./QuestionnaireContent";
import { materialTypes, questionnaireStatuses, reportStatuses, testStatuses } from "../../format";
import RefreshButton from "../../components/RefreshButton";

const detailNames = {
  report: "レポートの内容",
  test: "テストの概要",
  questionnaire: "アンケートの詳細",
};

export default function MaterialDetail() {
  const workspace = useWorkspace();
  const params = useParams<{ courseId: string; materialId: string }>();
  const courseId = () => decodeRouteParam(params.courseId);
  const materialId = () => decodeRouteParam(params.materialId);
  const detail = createOperation<Result<"getMaterial">>();
  const material = () => detail.data()?.material;
  const type = () => material()?.type;
  const archived = () => material()?.archived ?? false;
  const listingStatus = () => {
    const item = material();
    switch (item?.type) {
      case "report":
        return reportStatuses[item.status];
      case "test":
        return testStatuses[item.status];
      case "questionnaire":
        return questionnaireStatuses[item.status];
    }
  };
  const isHistoricalDetail = (retrievedAt?: string | null) => {
    const item = material();
    return (
      !!item &&
      (archived() ||
        !item.materialLinkAvailable ||
        (!!item.retrievedAt &&
          !!retrievedAt &&
          Date.parse(retrievedAt) < Date.parse(item.retrievedAt)))
    );
  };
  const detailName = () => {
    const kind = type();
    if (kind === "report" || kind === "test" || kind === "questionnaire") return detailNames[kind];
  };
  const syncLabel = () => {
    const kind = type();
    return kind && kind !== "material" ? `${materialTypes[kind]}を同期` : "資料を同期";
  };
  const load = (id: string, sync: Sync) =>
    detail.run((observe) => workspace.api.detail(id, sync, observe));
  async function loadInitial(id: string) {
    const saved = await load(id, "auto");
    if (
      saved &&
      id === materialId() &&
      !saved.material.archived &&
      saved.material.materialLinkAvailable &&
      ((saved.material.type === "test" && !saved.testOverview) ||
        (saved.material.type === "questionnaire" && !saved.questionnaire))
    ) {
      // Keep the saved listing visible while fetching its missing detail.
      await load(id, "true");
    }
  }
  createEffect(materialId, (id) => {
    detail.clear();
    void loadInitial(id);
  });
  return (
    <>
      <PageHeader
        title={detail.data()?.material.name ?? "教材の詳細"}
        ancestors={[
          { label: "講義一覧", href: "/" },
          {
            label: detail.data()?.course.name ?? workspace.courseName(courseId()),
            href: coursePath(courseId()),
          },
        ]}
        icon={
          <Show when={detail.data()?.material}>
            {(material) => <MaterialIcon type={material().type} open />}
          </Show>
        }
      >
        <RefreshButton
          label={syncLabel()}
          disabled={detail.pending()}
          onClick={() => void load(materialId(), "true")}
        />
      </PageHeader>
      <div class="page-content">
        <Show when={detail.data()?.material}>
          {(material) => <MaterialInfo material={material()} />}
        </Show>
        <Show when={listingStatus()}>
          {(status) => <small class="muted-note">教材一覧での状況: {status()}</small>}
        </Show>
        <Progress pending={detail.pending()} error={detail.error()} status={detail.status()} />
        <Switch
          fallback={
            <>
              <div class="section-intro">
                <h2>資料</h2>
                <span class="muted-note tnum">{detail.data()?.resources?.length ?? 0}件</span>
              </div>
              <HoverList>
                <ul class="item-list resource-list">
                  <For
                    each={detail.data()?.resources ?? []}
                    keyed={(resource) => resource.lmsResourceId}
                    fallback={
                      <li class="no-content">
                        {detail.pending()
                          ? "資料を読み込んでいます。"
                          : detail.data()?.material.archived
                            ? "過去に取得した資料データがありません。"
                            : "資料がありません。"}
                      </li>
                    }
                  >
                    {(resource) => (
                      <ResourceRow
                        api={workspace.api}
                        materialId={materialId()}
                        resource={resource()}
                        reload={() => void load(materialId(), "false")}
                      />
                    )}
                  </For>
                </ul>
              </HoverList>
            </>
          }
        >
          <Match when={detail.data()?.report}>
            {(report) => (
              <ReportContent
                report={report()}
                archived={isHistoricalDetail(report().retrievedAt)}
              />
            )}
          </Match>
          <Match when={detail.data()?.testOverview}>
            {(overview) => (
              <TestOverviewContent
                overview={overview()}
                archived={isHistoricalDetail(overview().retrievedAt)}
              />
            )}
          </Match>
          <Match when={detail.data()?.questionnaire}>
            {(questionnaire) => (
              <QuestionnaireContent
                questionnaire={questionnaire()}
                archived={isHistoricalDetail(questionnaire().retrievedAt)}
              />
            )}
          </Match>
          <Match when={detailName()}>
            {(name) => (
              <p class="no-content">
                {detail.pending()
                  ? `${name()}を読み込んでいます。`
                  : archived()
                    ? `過去に取得した${name()}はありません。`
                    : `${name()}が取得されていません。`}
              </p>
            )}
          </Match>
        </Switch>
      </div>
    </>
  );
}
