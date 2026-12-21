# Read or synchronize material details

- **Method:** `GET`
- **Path:** `/materials/{materialId}`
- **Operation ID:** `getMaterial`

Valid requests return HTTP 200 with an SSE stream. The server sends zero or more running status events and one final status event (succeeded, blocked, cancelled, or failed). Exactly one result or error event follows the final status, then the stream closes. Operation outcomes do not change the HTTP status: authentication-required is blocked, cancelled is cancelled, and other errors are failed. HTTP errors describe request rejection before streaming. Disconnecting detaches observation; execution continues. Repeat the request to observe equivalent active work.

## Effective servers

- `/`

## Path parameters

- **`materialId` (required)**: `string`

## Query parameters

- **`sync`**: `string`, possible values: `"auto", "true", "false"`

  auto reads saved data or starts synchronization; false reads only; true starts synchronization.

## Responses

### 200 When sync=auto fetches missing details for a supported, linked, non-archived material with a saved listing, the first event is a single preview of that listing. Synchronization may already be in progress or complete when the preview is sent.

**Content type:** `text/event-stream`

array of [StreamEventWithPreview\_Detail](schemas/StreamEventWithPreview_Detail.md)

### 400, 403

- `400`
- `403`

**Content type:** `application/json`

schema: [ErrorBody](schemas/ErrorBody.md)

- **`error` (required)**: [HttpError](schemas/HttpError.md)

  A failure to handle an HTTP request, not the outcome of a streamed operation.

[API index](README.md)
