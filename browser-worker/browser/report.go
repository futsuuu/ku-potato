package browser

import (
	"context"
	_ "embed"
	"math"
	"regexp"
	"strconv"

	workerproto "github.com/futsuuu/ku-potato/browser-worker/protocol"
	"google.golang.org/protobuf/types/known/emptypb"
)

//go:embed report.js
var reportJS string

var fileSizeLimit = regexp.MustCompile(`^※ファイル容量は合計で([0-9]+)\s*(KB|MB|GB)までに制限されています。$`)

type reportPage struct {
	Status, CorrectionPolicy             string
	SubmissionPeriod, PromptHTML         *string
	TextAnswerAllowed, FileAnswerAllowed *bool
	FileLimit                            string
}

func (b *Browser) readReport(
	ctx context.Context,
	id string,
	listing *workerproto.ReportMaterial,
) (*workerproto.Report, error) {
	var page reportPage
	if err := b.readMaterialPage(ctx, id, "report", "提出期間", reportJS, &page); err != nil {
		return nil, err
	}
	report := parseReport(page, listing.GetStatus())
	if listing.GetStatus() == workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNVIEWED &&
		report.GetStatus() == workerproto.ReportStatus_REPORT_STATUS_UNSUBMITTED {
		listing.Status = workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNSUBMITTED
	}
	return report, nil
}

func parseReport(
	page reportPage,
	listingStatus workerproto.ReportMaterialStatus,
) *workerproto.Report {
	label := page.Status
	status := reportMaterialStatus(label)
	switch {
	case label == "未評価":
		// The detail page uses 未評価 for a report listed as 提出済.
		status = workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_SUBMITTED
	case status == workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNKNOWN:
		status = listingStatus
	}
	return &workerproto.Report{
		PromptHtml:        page.PromptHTML,
		Status:            reportDetailStatus(status),
		SubmissionPeriod:  parseSubmissionPeriod(page.SubmissionPeriod),
		CorrectionPolicy:  parseCorrectionPolicy(page.CorrectionPolicy),
		TextAnswerAllowed: page.TextAnswerAllowed,
		FileAnswerAllowed: page.FileAnswerAllowed,
		MaxTotalFileBytes: parseFileSizeLimit(page.FileLimit),
	}
}

func parseSubmissionPeriod(value *string) *workerproto.SubmissionPeriod {
	if value != nil {
		if optional(*value) {
			return &workerproto.SubmissionPeriod{
				Kind: &workerproto.SubmissionPeriod_Unlisted{Unlisted: &emptypb.Empty{}},
			}
		}
		if start, end := parseMaterialWindow(*value); start != nil || end != nil {
			return &workerproto.SubmissionPeriod{
				Kind: &workerproto.SubmissionPeriod_At{
					At: &workerproto.SubmissionWindow{StartsAt: start, DueAt: end},
				},
			}
		}
	}
	return &workerproto.SubmissionPeriod{
		Kind: &workerproto.SubmissionPeriod_Unknown{Unknown: &emptypb.Empty{}},
	}
}

func parseFileSizeLimit(value string) *int64 {
	match := fileSizeLimit.FindStringSubmatch(value)
	if match == nil {
		return nil
	}
	multiplier := map[string]int64{"KB": 1 << 10, "MB": 1 << 20, "GB": 1 << 30}[match[2]]
	size, err := strconv.ParseInt(match[1], 10, 64)
	if err != nil || size > math.MaxInt64/multiplier {
		return nil
	}
	return new(size * multiplier)
}

func reportDetailStatus(status workerproto.ReportMaterialStatus) workerproto.ReportStatus {
	switch status {
	case workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNVIEWED:
		return workerproto.ReportStatus_REPORT_STATUS_UNVIEWED
	case workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNSUBMITTED:
		return workerproto.ReportStatus_REPORT_STATUS_UNSUBMITTED
	case workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_SUBMITTED:
		return workerproto.ReportStatus_REPORT_STATUS_SUBMITTED
	case workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_RESUBMISSION_REQUIRED:
		return workerproto.ReportStatus_REPORT_STATUS_RESUBMISSION_REQUIRED
	case workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_EVALUATED:
		return workerproto.ReportStatus_REPORT_STATUS_EVALUATED
	case workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNSPECIFIED,
		workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNKNOWN:
	}
	return workerproto.ReportStatus_REPORT_STATUS_UNKNOWN
}
