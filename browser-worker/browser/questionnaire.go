package browser

import (
	"context"
	_ "embed"

	workerproto "github.com/futsuuu/ku-potato/browser-worker/protocol"
)

//go:embed questionnaire.js
var questionnaireJS string

type questionnairePage struct {
	Anonymity          string
	PublicationPeriod  string
	ResultsAvailableAt string
	CorrectionPolicy   string
	Questions          []struct {
		Prompt      string
		Description *string
		Required    bool
		Kind        string
		Choices     []string
	}
}

func (b *Browser) readQuestionnaire(
	ctx context.Context,
	id string,
	status workerproto.QuestionnaireStatus,
) (*workerproto.Questionnaire, error) {
	var page questionnairePage
	if err := b.readMaterialPage(
		ctx,
		id,
		"questionnaire",
		"匿名種別",
		questionnaireJS,
		&page,
	); err != nil {
		return nil, err
	}
	return parseQuestionnaire(page, status), nil
}

func parseQuestionnaire(
	page questionnairePage,
	status workerproto.QuestionnaireStatus,
) *workerproto.Questionnaire {
	opensAt, closesAt := parseMaterialWindow(page.PublicationPeriod)
	result := &workerproto.Questionnaire{
		Status:             status,
		OpensAt:            opensAt,
		ClosesAt:           closesAt,
		ResultsAvailableAt: parseMaterialTimestamp(page.ResultsAvailableAt),
		CorrectionPolicy:   parseCorrectionPolicy(page.CorrectionPolicy),
		Questions:          make([]*workerproto.QuestionnaireQuestion, 0, len(page.Questions)),
	}
	switch page.Anonymity {
	case "匿名":
		result.Anonymous = new(true)
	case "記名":
		result.Anonymous = new(false)
	}
	for _, question := range page.Questions {
		kind := workerproto.QuestionnaireQuestionKind_QUESTIONNAIRE_QUESTION_KIND_UNKNOWN
		switch question.Kind {
		case "single-choice":
			kind = workerproto.QuestionnaireQuestionKind_QUESTIONNAIRE_QUESTION_KIND_SINGLE_CHOICE
		case "multiple-choice":
			kind = workerproto.QuestionnaireQuestionKind_QUESTIONNAIRE_QUESTION_KIND_MULTIPLE_CHOICE
		case "free-response":
			kind = workerproto.QuestionnaireQuestionKind_QUESTIONNAIRE_QUESTION_KIND_FREE_RESPONSE
		}
		result.Questions = append(result.Questions, &workerproto.QuestionnaireQuestion{
			Prompt:      question.Prompt,
			Description: question.Description,
			Required:    question.Required,
			Kind:        kind,
			Choices:     question.Choices,
		})
	}
	return result
}
