package browser

import (
	"context"
	"errors"
	"regexp"
	"strconv"
	"strings"
	"time"

	"github.com/chromedp/cdproto"
	"github.com/chromedp/cdproto/runtime"
	cd "github.com/chromedp/chromedp"
	workerproto "github.com/futsuuu/ku-potato/browser-worker/protocol"
	"go.opentelemetry.io/otel"
	"go.opentelemetry.io/otel/attribute"
	"go.opentelemetry.io/otel/codes"
	"go.opentelemetry.io/otel/trace"
	"google.golang.org/protobuf/types/known/emptypb"
	"google.golang.org/protobuf/types/known/timestamppb"
)

var (
	weekdayLabel        = regexp.MustCompile(`\s*[(（][日月火水木金土][)）]\s*`)
	unlimitedCorrection = regexp.MustCompile(`^(?:可|訂正[0-9]+回目)[(（]回数制限なし[)）]$`)
	correctionLimit     = regexp.MustCompile(`^可[(（]([0-9]+)回まで[)）]$`)
)

func (b *Browser) readMaterialDetails(
	ctx context.Context,
	snapshot *workerproto.Snapshot,
	material *workerproto.Material,
) error {
	if !material.GetMaterialLinkAvailable() {
		return nil
	}
	id := material.GetId().GetValue()
	switch kind := material.GetKind().(type) {
	case *workerproto.Material_Document:
		resources, err := b.readDocumentResources(ctx, material)
		if resources != nil {
			snapshot.Detail = &workerproto.Snapshot_ResourceList{ResourceList: resources}
		}
		return err
	case *workerproto.Material_Report:
		report, err := b.readReport(ctx, id, kind.Report)
		if err == nil {
			snapshot.Detail = &workerproto.Snapshot_Report{Report: report}
		}
		return err
	case *workerproto.Material_Test:
		overview, err := b.readTestOverview(ctx, id, kind.Test.GetStatus())
		if err == nil {
			snapshot.Detail = &workerproto.Snapshot_TestOverview{TestOverview: overview}
		}
		return err
	case *workerproto.Material_Questionnaire:
		questionnaire, err := b.readQuestionnaire(ctx, id, kind.Questionnaire.GetStatus())
		if err == nil {
			snapshot.Detail = &workerproto.Snapshot_Questionnaire{Questionnaire: questionnaire}
		}
		return err
	}
	return nil
}

func (b *Browser) readDocumentResources(
	ctx context.Context,
	material *workerproto.Material,
) (*workerproto.ResourceList, error) {
	if material.GetDocument().
		GetResourceAvailability() !=
		workerproto.LinkAvailability_LINK_AVAILABILITY_AVAILABLE {
		return nil, nil
	}
	var resources *workerproto.ResourceList
	err := b.withMaterialPage(ctx, material.GetId().GetValue(), "document", "資料名", `
		[...document.querySelectorAll('th')].some(e => e.textContent.trim() === '資料名')
	`, func(ctx context.Context) error {
		var err error
		resources, err = b.readResources(ctx)
		return err
	})
	return resources, err
}

func (b *Browser) withMaterialPage(
	ctx context.Context,
	id, kind, marker, ready string,
	read func(context.Context) error,
) (err error) {
	ctx, span := otel.Tracer("browser-worker").
		Start(ctx, "browser.material.detail", trace.WithAttributes(
			attribute.String("lms.material.kind", kind),
			attribute.String("lms.material.expected_marker", marker),
		))
	stage := "click-title"
	span.AddEvent(stage)
	defer func() {
		if err != nil {
			span.SetAttributes(attribute.String("lms.material.stage", stage))
			recordMaterialPageError(ctx, span, err)
		}
		span.End()
	}()

	// Click only the title link, not submission, test-start, or answer controls.
	if err = cd.Run(ctx, cd.Evaluate(`
		document.querySelector('td.kyozaititleCell#' + CSS.escape(`+js(id)+`) + ' a').click()
	`, nil)); err != nil {
		return err
	}
	stage = "wait-page"
	span.AddEvent(stage)
	state, err := b.waitForMaterialPage(ctx, ready)
	span.SetAttributes(attribute.String("lms.material.page_state", state))
	if err != nil {
		return err
	}
	stage = "extract"
	span.AddEvent(stage)
	return read(ctx)
}

func (b *Browser) waitForMaterialPage(ctx context.Context, ready string) (string, error) {
	// Return only fixed states, never URLs or DOM content, for telemetry.
	expression := `(() => {
		if (location.origin !== ` + js(b.opts.LMSURL) + `) return 'other-origin';
		if (!/^\/lms\/corsColl\/doLinkKyozaiTitle(?:;|$)/.test(location.pathname)) return 'unexpected-route';
		// Wait for the full DOM, not images or other subresources.
		if (document.readyState === 'loading') return 'loading';
		return (` + ready + `) ? 'ready' : 'marker-missing';
	})()`
	state := "not-observed"
	// Evaluate on each iteration: chromedp.Poll can lose exceptions thrown
	// from its timer callbacks, leaving the caller waiting for a timeout.
	for ctx.Err() == nil {
		var observed string
		err := cd.Run(ctx, cd.Evaluate(expression, &observed))
		if err == nil {
			state = observed
			if state == "ready" {
				return state, nil
			}
		} else if !navigationInterruptedEvaluation(err) {
			return state, err
		}
		select {
		case <-ctx.Done():
		case <-time.After(100 * time.Millisecond):
		}
	}
	return state, ctx.Err()
}

func navigationInterruptedEvaluation(err error) bool {
	// Retry when navigation replaces the execution context, but not when the
	// page script itself throws an exception.
	protocolError, ok := errors.AsType[*cdproto.Error](err)
	if !ok {
		return false
	}
	message := strings.ToLower(protocolError.Message)
	return strings.Contains(message, "navigated or closed") ||
		strings.Contains(message, "execution context was destroyed") ||
		strings.Contains(message, "cannot find context") ||
		strings.Contains(message, "cannot find default execution context")
}

func recordMaterialPageError(ctx context.Context, span trace.Span, err error) {
	reason := "browser-error"
	switch {
	case errors.Is(err, context.DeadlineExceeded), errors.Is(err, context.Canceled) &&
		errors.Is(context.Cause(ctx), context.DeadlineExceeded):
		reason = "deadline-exceeded"
	case errors.Is(err, context.Canceled):
		reason = "cancelled"
	default:
		if exception, ok := errors.AsType[*runtime.ExceptionDetails](err); ok {
			reason = "javascript-exception"
			class := "Error"
			if exception.Exception != nil {
				switch exception.Exception.ClassName {
				case "TypeError", "ReferenceError", "SyntaxError", "RangeError":
					class = exception.Exception.ClassName
				}
			}
			// A raw CDP exception can include page content or a session URL.
			span.AddEvent("exception", trace.WithAttributes(
				attribute.String("exception.type", class),
				attribute.Int64("js.line", exception.LineNumber+1),
				attribute.Int64("js.column", exception.ColumnNumber+1),
			))
		}
	}
	span.SetStatus(codes.Error, reason)
}

const materialFieldReaderJS = `(() => {
	const text = (element) => (element.innerText || '').replace(/\s+/g, ' ').trim();
	// KU-LMS report scripts replace the global Map constructor.
	const cells = Object.create(null);
	for (const heading of document.querySelectorAll('table.lms-form-table th')) {
		const cell = heading.nextElementSibling;
		if (cell?.matches('td')) cells[text(heading)] = cell;
	}
	return (label) => {
		const cell = cells[label];
		return cell ? text(cell) : null;
	};
})()`

func (b *Browser) readMaterialPage(
	ctx context.Context,
	id, kind, heading, script string,
	result any,
) error {
	return b.withMaterialPage(
		ctx,
		id,
		kind,
		heading,
		materialFieldReaderJS+`(`+js(heading)+`) !== null`,
		func(ctx context.Context) error {
			expression := `(() => {
			const readPage = ` + script + `
			return readPage(` + materialFieldReaderJS + `);
		})()`
			return cd.Run(ctx, cd.Evaluate(expression, result))
		},
	)
}

func parseCorrectionPolicy(value string) *workerproto.CorrectionPolicy {
	switch {
	case value == "不可":
		return &workerproto.CorrectionPolicy{
			Kind: &workerproto.CorrectionPolicy_NotAllowed{NotAllowed: &emptypb.Empty{}},
		}
	case unlimitedCorrection.MatchString(value):
		return &workerproto.CorrectionPolicy{
			Kind: &workerproto.CorrectionPolicy_Unlimited{Unlimited: &emptypb.Empty{}},
		}
	default:
		if match := correctionLimit.FindStringSubmatch(value); match != nil {
			if limit, err := strconv.ParseInt(match[1], 10, 64); err == nil {
				return &workerproto.CorrectionPolicy{
					Kind: &workerproto.CorrectionPolicy_Limited{Limited: limit},
				}
			}
		}
		return &workerproto.CorrectionPolicy{
			Kind: &workerproto.CorrectionPolicy_Unknown{Unknown: &emptypb.Empty{}},
		}
	}
}

func parseMaterialTimestamp(value string) *timestamppb.Timestamp {
	raw := strings.TrimSpace(weekdayLabel.ReplaceAllString(value, " "))
	date, err := parseDate(raw)
	if err != nil || date == nil {
		return nil
	}
	stamp := timestamppb.New(*date)
	if stamp.CheckValid() != nil {
		return nil
	}
	return stamp
}

func parseMaterialWindow(value string) (start, end *timestamppb.Timestamp) {
	before, after, hasStart := strings.Cut(value, "から")
	if hasStart {
		start = parseMaterialTimestamp(before)
	} else {
		after = before
	}
	if due, ok := strings.CutSuffix(strings.TrimSpace(after), "まで"); ok {
		end = parseMaterialTimestamp(due)
	}
	if start != nil && end != nil && end.AsTime().Before(start.AsTime()) {
		return nil, nil
	}
	return start, end
}
