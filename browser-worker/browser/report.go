package browser

import (
	"context"
	_ "embed"
	"math"
	"regexp"
	"strconv"

	"github.com/futsuuu/ku-potato/browser-worker/protocol"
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
	listing *protocol.ReportMaterial,
) (*protocol.Report, error) {
	var page reportPage
	if err := b.readMaterialPage(ctx, id, "report", "提出期間", reportJS, &page); err != nil {
		return nil, err
	}
	report := parseReport(page, listing.GetStatus())
	if listing.GetStatus() == protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNVIEWED &&
		report.GetStatus() == protocol.ReportStatus_REPORT_STATUS_UNSUBMITTED {
		listing.Status = protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNSUBMITTED
	}
	return report, nil
}

func parseReport(
	page reportPage,
	listingStatus protocol.ReportMaterialStatus,
) *protocol.Report {
	label := page.Status
	status := reportMaterialStatus(label)
	switch {
	case label == "未評価":
		// The detail page uses 未評価 for a report listed as 提出済.
		status = protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_SUBMITTED
	case status == protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNKNOWN:
		status = listingStatus
	}
	return &protocol.Report{
		PromptHtml:        page.PromptHTML,
		Status:            reportDetailStatus(status),
		SubmissionPeriod:  parseSubmissionPeriod(page.SubmissionPeriod),
		CorrectionPolicy:  parseCorrectionPolicy(page.CorrectionPolicy),
		TextAnswerAllowed: page.TextAnswerAllowed,
		FileAnswerAllowed: page.FileAnswerAllowed,
		MaxTotalFileBytes: parseFileSizeLimit(page.FileLimit),
	}
}

func parseSubmissionPeriod(value *string) *protocol.SubmissionPeriod {
	if value != nil {
		if optional(*value) {
			return &protocol.SubmissionPeriod{
				Kind: &protocol.SubmissionPeriod_Unlisted{Unlisted: &emptypb.Empty{}},
			}
		}
		if start, end := parseMaterialWindow(*value); start != nil || end != nil {
			return &protocol.SubmissionPeriod{
				Kind: &protocol.SubmissionPeriod_At{
					At: &protocol.SubmissionWindow{StartsAt: start, DueAt: end},
				},
			}
		}
	}
	return &protocol.SubmissionPeriod{
		Kind: &protocol.SubmissionPeriod_Unknown{Unknown: &emptypb.Empty{}},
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

func reportDetailStatus(status protocol.ReportMaterialStatus) protocol.ReportStatus {
	switch status {
	case protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNVIEWED:
		return protocol.ReportStatus_REPORT_STATUS_UNVIEWED
	case protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNSUBMITTED:
		return protocol.ReportStatus_REPORT_STATUS_UNSUBMITTED
	case protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_SUBMITTED:
		return protocol.ReportStatus_REPORT_STATUS_SUBMITTED
	case protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_RESUBMISSION_REQUIRED:
		return protocol.ReportStatus_REPORT_STATUS_RESUBMISSION_REQUIRED
	case protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_EVALUATED:
		return protocol.ReportStatus_REPORT_STATUS_EVALUATED
	case protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNSPECIFIED,
		protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNKNOWN:
	}
	return protocol.ReportStatus_REPORT_STATUS_UNKNOWN
}
