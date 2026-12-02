package browser

import (
	"context"
	_ "embed"
	"math"
	"strconv"
	"strings"

	workerproto "github.com/futsuuu/ku-potato/browser-worker/protocol"
)

//go:embed test_overview.js
var testOverviewJS string

type testOverviewPage struct {
	Status             string
	QuestionCount      string
	MaximumScore       string
	TimeLimitMinutes   string
	AttemptNumber      string
	RemainingAttempts  string
	PublicationPeriod  string
	SubmissionDueAt    string
	ResultsAvailableAt string
	Precautions        *string
}

func (b *Browser) readTestOverview(
	ctx context.Context,
	id string,
	listingStatus workerproto.TestStatus,
) (*workerproto.TestOverview, error) {
	var page testOverviewPage
	if err := b.readMaterialPage(ctx, id, "test", "問題数", testOverviewJS, &page); err != nil {
		return nil, err
	}
	return parseTestOverview(page, listingStatus), nil
}

func parseTestOverview(
	page testOverviewPage,
	listingStatus workerproto.TestStatus,
) *workerproto.TestOverview {
	status := testMaterialStatus(page.Status)
	if status == workerproto.TestStatus_TEST_STATUS_UNKNOWN {
		status = listingStatus
	}
	opensAt, closesAt := parseMaterialWindow(page.PublicationPeriod)
	submissionDue, _ := strings.CutSuffix(page.SubmissionDueAt, "まで")
	return &workerproto.TestOverview{
		Status:             status,
		QuestionCount:      parseTestCount(page.QuestionCount, "", ""),
		MaximumScore:       parseTestScore(page.MaximumScore),
		TimeLimitMinutes:   parseTestCount(page.TimeLimitMinutes, "", "分"),
		AttemptNumber:      parseTestCount(page.AttemptNumber, "", "回目"),
		RemainingAttempts:  parseTestCount(page.RemainingAttempts, "残り", "回"),
		OpensAt:            opensAt,
		ClosesAt:           closesAt,
		SubmissionDueAt:    parseMaterialTimestamp(submissionDue),
		ResultsAvailableAt: parseMaterialTimestamp(page.ResultsAvailableAt),
		Precautions:        page.Precautions,
	}
}

func parseTestCount(value, prefix, suffix string) *uint32 {
	value, hasPrefix := strings.CutPrefix(value, prefix)
	value, hasSuffix := strings.CutSuffix(value, suffix)
	if !hasPrefix || !hasSuffix {
		return nil
	}
	count, err := strconv.ParseUint(strings.TrimSpace(value), 10, 32)
	if err != nil {
		return nil
	}
	return new(uint32(count))
}

func parseTestScore(value string) *float64 {
	value, ok := strings.CutSuffix(value, "点")
	if !ok {
		return nil
	}
	score, err := strconv.ParseFloat(strings.TrimSpace(value), 64)
	if err != nil || math.IsNaN(score) || math.IsInf(score, 0) || score < 0 {
		return nil
	}
	return &score
}
