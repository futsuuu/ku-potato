package browser

import (
	"math"
	"net/url"
	"regexp"
	"time"

	"github.com/futsuuu/ku-potato/browser-worker/protocol"
	"google.golang.org/protobuf/types/known/emptypb"
	"google.golang.org/protobuf/types/known/timestamppb"
)

var (
	materialID = regexp.MustCompile(`^[A-Z]+\d+$`)
	resourceID = regexp.MustCompile(`^SRS\d+$`)
)

func course(name, id, schedule string, weekday, period *int64) (*protocol.Course, error) {
	result := &protocol.Course{Name: name}
	if id == "" {
		result.Access = &protocol.Course_Unavailable{Unavailable: &emptypb.Empty{}}
	} else {
		if len(id) > 200 {
			return nil, Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "講義IDが不正です。")
		}
		result.Access = &protocol.Course_Available{Available: &protocol.CourseId{Value: id}}
	}
	switch schedule {
	case "scheduled":
		if weekday == nil || period == nil || *weekday < 1 || *weekday > 7 || *period < 1 ||
			*period > math.MaxInt32 {
			return nil, Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "講義の時間割が不正です。")
		}
		result.Schedule = &protocol.Course_Scheduled{
			Scheduled: &protocol.Schedule{Weekday: int32(*weekday), Period: int32(*period)},
		}
	case "other":
		result.Schedule = &protocol.Course_Other{Other: &emptypb.Empty{}}
	case "unknown":
		result.Schedule = &protocol.Course_UnknownSchedule{UnknownSchedule: &emptypb.Empty{}}
	default:
		return nil, Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "講義の時間割が不正です。")
	}
	return result, nil
}

func calendarDate(value string) (*protocol.CalendarDate, error) {
	if value == "" {
		return nil, nil
	}
	parsed, err := time.Parse("2006-01-02", value)
	if err != nil || parsed.Format("2006-01-02") != value {
		return nil, Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "LMSの日付を解析できません。")
	}
	return &protocol.CalendarDate{
		Year:  int32(parsed.Year()),
		Month: int32(parsed.Month()),
		Day:   int32(parsed.Day()),
	}, nil
}

func publicationDeadline(value string) (*protocol.PublicationDeadline, error) {
	result := &protocol.PublicationDeadline{}
	switch value {
	case "", "unknown":
		result.Value = &protocol.PublicationDeadline_Unknown{Unknown: &emptypb.Empty{}}
	case "no-deadline":
		result.Value = &protocol.PublicationDeadline_Unlisted{Unlisted: &emptypb.Empty{}}
	case "unavailable":
		result.Value = &protocol.PublicationDeadline_Closed{Closed: &emptypb.Empty{}}
	default:
		date, err := time.Parse(time.RFC3339, value)
		if err != nil {
			return nil, Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "LMSの日付を解析できません。")
		}
		stamp := timestamppb.New(date)
		if stamp.CheckValid() != nil {
			return nil, Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "LMSの日付を解析できません。")
		}
		result.Value = &protocol.PublicationDeadline_At{At: stamp}
	}
	return result, nil
}

func material(raw rawMaterial, kind, deadline string) (*protocol.Material, error) {
	if !materialID.MatchString(raw.ID) {
		return nil, Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "教材IDが不正です。")
	}
	value, err := publicationDeadline(deadline)
	if err != nil {
		return nil, err
	}
	result := &protocol.Material{
		Id:                    &protocol.MaterialId{Value: raw.ID},
		Name:                  raw.Name,
		PublicationDeadline:   value,
		MaterialLinkAvailable: raw.Linked,
	}
	switch kind {
	case "material":
		availability := protocol.LinkAvailability_LINK_AVAILABILITY_UNAVAILABLE
		if raw.Linked {
			availability = protocol.LinkAvailability_LINK_AVAILABILITY_AVAILABLE
		}
		result.Kind = &protocol.Material_Document{
			Document: &protocol.DocumentMaterial{
				Status:               documentMaterialStatus(raw.Status),
				ResourceAvailability: availability,
			},
		}
	case "report":
		result.Kind = &protocol.Material_Report{
			Report: &protocol.ReportMaterial{
				Status: reportMaterialStatus(raw.Status),
			},
		}
	case "test":
		result.Kind = &protocol.Material_Test{
			Test: &protocol.TestMaterial{Status: testMaterialStatus(raw.Status)},
		}
	case "questionnaire":
		result.Kind = &protocol.Material_Questionnaire{
			Questionnaire: &protocol.QuestionnaireMaterial{
				Status: questionnaireMaterialStatus(raw.Status),
			},
		}
	case "e-learning":
		result.Kind = &protocol.Material_ELearning{
			ELearning: &protocol.ELearningMaterial{Status: eLearningMaterialStatus(raw.Status)},
		}
	case "board":
		result.Kind = &protocol.Material_Board{
			Board: &protocol.BoardMaterial{Status: protocol.BoardStatus_BOARD_STATUS_UNKNOWN},
		}
	case "feedback":
		result.Kind = &protocol.Material_Feedback{
			Feedback: &protocol.FeedbackMaterial{
				Status: protocol.FeedbackStatus_FEEDBACK_STATUS_UNKNOWN,
			},
		}
	case "unknown":
		result.Kind = &protocol.Material_Unknown{Unknown: &emptypb.Empty{}}
	default:
		return nil, Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "未対応の教材種別です。")
	}
	return result, nil
}

func documentMaterialStatus(value string) protocol.DocumentStatus {
	switch value {
	case "未参照":
		return protocol.DocumentStatus_DOCUMENT_STATUS_UNVIEWED
	case "参照済":
		return protocol.DocumentStatus_DOCUMENT_STATUS_VIEWED
	case "一部参照":
		return protocol.DocumentStatus_DOCUMENT_STATUS_PARTIALLY_VIEWED
	default:
		return protocol.DocumentStatus_DOCUMENT_STATUS_UNKNOWN
	}
}

func reportMaterialStatus(value string) protocol.ReportMaterialStatus {
	switch value {
	case "未参照":
		return protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNVIEWED
	case "未提出":
		return protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNSUBMITTED
	case "提出済":
		return protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_SUBMITTED
	case "再提出":
		return protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_RESUBMISSION_REQUIRED
	case "評価済":
		return protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_EVALUATED
	default:
		return protocol.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNKNOWN
	}
}

func testMaterialStatus(value string) protocol.TestStatus {
	switch value {
	case "未実施":
		return protocol.TestStatus_TEST_STATUS_NOT_STARTED
	case "実施中":
		return protocol.TestStatus_TEST_STATUS_IN_PROGRESS
	case "実施済":
		return protocol.TestStatus_TEST_STATUS_COMPLETED
	default:
		return protocol.TestStatus_TEST_STATUS_UNKNOWN
	}
}

func questionnaireMaterialStatus(value string) protocol.QuestionnaireStatus {
	switch value {
	case "未回答":
		return protocol.QuestionnaireStatus_QUESTIONNAIRE_STATUS_UNANSWERED
	case "回答済":
		return protocol.QuestionnaireStatus_QUESTIONNAIRE_STATUS_ANSWERED
	default:
		return protocol.QuestionnaireStatus_QUESTIONNAIRE_STATUS_UNKNOWN
	}
}

func eLearningMaterialStatus(value string) protocol.ELearningStatus {
	switch value {
	case "未実施":
		return protocol.ELearningStatus_E_LEARNING_STATUS_NOT_STARTED
	case "実施中":
		return protocol.ELearningStatus_E_LEARNING_STATUS_IN_PROGRESS
	case "実施済":
		return protocol.ELearningStatus_E_LEARNING_STATUS_COMPLETED
	default:
		return protocol.ELearningStatus_E_LEARNING_STATUS_UNKNOWN
	}
}

func resource(id, name, kind, rawURL string) (*protocol.Resource, error) {
	if !resourceID.MatchString(id) {
		return nil, Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "資料IDが不正です。")
	}
	result := &protocol.Resource{
		Id:     &protocol.ResourceId{Value: id},
		Name:   name,
		Status: protocol.ResourceStatus_RESOURCE_STATUS_UNKNOWN,
	}
	switch kind {
	case "ファイル資料":
		result.Content = &protocol.Resource_File{File: &protocol.ResourceFile{Url: rawURL}}
	case "外部資料":
		parsed, err := url.Parse(rawURL)
		if err != nil || parsed.Hostname() == "" || parsed.User != nil ||
			(parsed.Scheme != "http" && parsed.Scheme != "https") {
			return nil, Fail(
				protocol.FailureReason_FAILURE_REASON_SOURCE,
				"外部資料URLはHTTP(S)である必要があります。",
			)
		}
		result.Content = &protocol.Resource_ExternalUrl{ExternalUrl: rawURL}
	default:
		result.Content = &protocol.Resource_Unknown{
			Unknown: &protocol.ResourceUnknown{Url: rawURL},
		}
	}
	return result, nil
}
