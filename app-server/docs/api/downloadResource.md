# Acquire and save an LMS file or return an external link

- **Method:** `POST`
- **Path:** `/materials/{materialId}/resources/{resourceId}/download`
- **Operation ID:** `downloadResource`

Valid requests return HTTP 200 with an SSE stream. The server sends zero or more running status events and one final status event (succeeded, blocked, cancelled, or failed). Exactly one result or error event follows the final status, then the stream closes. Operation outcomes do not change the HTTP status: authentication-required is blocked, cancelled is cancelled, and other errors are failed. HTTP errors describe request rejection before streaming. Disconnecting detaches observation; execution continues. Repeat the request to observe equivalent active work.

## Effective servers

- `/`

## Path parameters

- **`materialId` (required)**: `string`
- **`resourceId` (required)**: `string`

## Responses

### 200 The job timeout applies until saved-file publication begins. Once publication begins, the stream waits for the save result.

**Content type:** `text/event-stream`

array of [StreamEvent\_Download](schemas/StreamEvent_Download.md)

### 400, 403

- `400`
- `403`

**Content type:** `application/json`

schema: [ErrorBody](schemas/ErrorBody.md)

- **`error` (required)**: [HttpError](schemas/HttpError.md)

  A failure to handle an HTTP request, not the outcome of a streamed operation.

[API index](README.md)
