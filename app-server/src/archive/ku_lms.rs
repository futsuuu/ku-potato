use sea_orm::ActiveModelTrait as _;
use sea_orm::ColumnTrait as _;
use sea_orm::EntityTrait as _;
use sea_orm::QueryFilter as _;
use sea_orm::QueryOrder as _;
use sea_orm::QuerySelect as _;
use sea_orm::QueryTrait as _;

pub async fn append(
    connection: &sea_orm::DatabaseTransaction,
    timestamp: super::Timestamp,
    snapshot: crate::model::Snapshot,
) -> Result<Option<super::ResourceRetrieval>, super::Error> {
    if let Some(listing) = snapshot.courses {
        let id = uuid::Uuid::new_v4().to_string();
        super::entity::lms_course_retrievals::ActiveModel {
            id: sea_orm::ActiveValue::Set(id.clone()),
            retrieved_at: sea_orm::ActiveValue::Set(timestamp.retrieved_at_millis),
            timestamp_millis: sea_orm::ActiveValue::Set(timestamp.logical_millis),
            timestamp_counter: sea_orm::ActiveValue::Set(timestamp.logical_counter),
            academic_year: sea_orm::ActiveValue::Set(listing.academic_year.into()),
        }
        .insert(connection)
        .await?;

        for (position, course) in listing.entries.into_iter().enumerate() {
            super::entity::lms_courses::ActiveModel {
                retrieval_id: sea_orm::ActiveValue::Set(id.clone()),
                position: sea_orm::ActiveValue::Set(position as i64),
                ..course.into()
            }
            .insert(connection)
            .await?;
        }
    }
    if let Some(materials) = snapshot.materials {
        let id = uuid::Uuid::new_v4().to_string();
        super::entity::lms_course_material_retrievals::ActiveModel {
            id: sea_orm::ActiveValue::Set(id.clone()),
            retrieved_at: sea_orm::ActiveValue::Set(timestamp.retrieved_at_millis),
            timestamp_millis: sea_orm::ActiveValue::Set(timestamp.logical_millis),
            timestamp_counter: sea_orm::ActiveValue::Set(timestamp.logical_counter),
            lms_course_id: sea_orm::ActiveValue::Set(materials.course_id.as_ref().to_owned()),
        }
        .insert(connection)
        .await?;

        let mut position = 0;
        for (folder_position, folder) in materials.folders.into_iter().enumerate() {
            super::entity::lms_course_material_folders::ActiveModel {
                retrieval_id: sea_orm::ActiveValue::Set(id.clone()),
                position: sea_orm::ActiveValue::Set(folder_position as i64),
                name: sea_orm::ActiveValue::Set(folder.name),
                class_date: sea_orm::ActiveValue::Set(
                    folder.class_date.map(|date| date.to_string()),
                ),
                description_html: sea_orm::ActiveValue::Set(folder.description_html),
            }
            .insert(connection)
            .await?;
            for material in folder.materials {
                super::entity::lms_course_materials::ActiveModel {
                    retrieval_id: sea_orm::ActiveValue::Set(id.clone()),
                    position: sea_orm::ActiveValue::Set(position),
                    folder_position: sea_orm::ActiveValue::Set(folder_position as i64),
                    ..material.try_into()?
                }
                .insert(connection)
                .await?;
                position += 1;
            }
        }
    }
    let Some(contents) = snapshot.contents else {
        return Ok(None);
    };
    match contents.detail {
        Some(crate::model::MaterialContent::Resources(resources)) => {
            let id = uuid::Uuid::new_v4().to_string();
            super::entity::lms_material_resource_retrievals::ActiveModel {
                id: sea_orm::ActiveValue::Set(id.clone()),
                retrieved_at: sea_orm::ActiveValue::Set(timestamp.retrieved_at_millis),
                timestamp_millis: sea_orm::ActiveValue::Set(timestamp.logical_millis),
                timestamp_counter: sea_orm::ActiveValue::Set(timestamp.logical_counter),
                lms_material_id: sea_orm::ActiveValue::Set(
                    contents.material_id.as_ref().to_owned(),
                ),
            }
            .insert(connection)
            .await?;

            for (position, resource) in resources.into_iter().enumerate() {
                super::entity::lms_material_resources::ActiveModel {
                    retrieval_id: sea_orm::ActiveValue::Set(id.clone()),
                    position: sea_orm::ActiveValue::Set(position as i64),
                    ..resource.try_into()?
                }
                .insert(connection)
                .await?;
            }
            return Ok(Some(super::ResourceRetrieval {
                id,
                material_id: contents.material_id,
            }));
        }
        Some(crate::model::MaterialContent::Report(report)) => {
            super::entity::lms_report_details::ActiveModel {
                id: sea_orm::ActiveValue::Set(uuid::Uuid::new_v4().to_string()),
                retrieved_at: sea_orm::ActiveValue::Set(timestamp.retrieved_at_millis),
                timestamp_millis: sea_orm::ActiveValue::Set(timestamp.logical_millis),
                timestamp_counter: sea_orm::ActiveValue::Set(timestamp.logical_counter),
                lms_material_id: sea_orm::ActiveValue::Set(
                    contents.material_id.as_ref().to_owned(),
                ),
                ..report.try_into()?
            }
            .insert(connection)
            .await?;
        }
        Some(crate::model::MaterialContent::TestOverview(test)) => {
            super::entity::lms_test_overviews::ActiveModel {
                id: sea_orm::ActiveValue::Set(uuid::Uuid::new_v4().to_string()),
                retrieved_at: sea_orm::ActiveValue::Set(timestamp.retrieved_at_millis),
                timestamp_millis: sea_orm::ActiveValue::Set(timestamp.logical_millis),
                timestamp_counter: sea_orm::ActiveValue::Set(timestamp.logical_counter),
                lms_material_id: sea_orm::ActiveValue::Set(
                    contents.material_id.as_ref().to_owned(),
                ),
                ..test.try_into()?
            }
            .insert(connection)
            .await?;
        }
        Some(crate::model::MaterialContent::Questionnaire(questionnaire)) => {
            insert_questionnaire(connection, &timestamp, &contents.material_id, questionnaire)
                .await?;
        }
        None => (),
    }
    Ok(None)
}

async fn insert_questionnaire(
    connection: &sea_orm::DatabaseTransaction,
    timestamp: &super::Timestamp,
    material: &crate::model::MaterialId,
    questionnaire: crate::model::Questionnaire,
) -> Result<(), super::Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let correction = super::mapping::correction_columns(&questionnaire.correction)?;
    super::entity::lms_questionnaires::ActiveModel {
        id: sea_orm::ActiveValue::Set(id.clone()),
        retrieved_at: sea_orm::ActiveValue::Set(timestamp.retrieved_at_millis),
        timestamp_millis: sea_orm::ActiveValue::Set(timestamp.logical_millis),
        timestamp_counter: sea_orm::ActiveValue::Set(timestamp.logical_counter),
        lms_material_id: sea_orm::ActiveValue::Set(material.as_ref().to_owned()),
        status: sea_orm::ActiveValue::Set(super::mapping::enum_text(&questionnaire.status)?),
        opens_at: sea_orm::ActiveValue::Set(
            questionnaire.opens_at.map(|value| value.timestamp_millis()),
        ),
        closes_at: sea_orm::ActiveValue::Set(
            questionnaire
                .closes_at
                .map(|value| value.timestamp_millis()),
        ),
        results_available_at: sea_orm::ActiveValue::Set(
            questionnaire
                .results_available_at
                .map(|value| value.timestamp_millis()),
        ),
        anonymous: sea_orm::ActiveValue::Set(questionnaire.anonymous),
        correction_mode: sea_orm::ActiveValue::Set(correction.mode.into()),
        correction_limit: sea_orm::ActiveValue::Set(correction.limit),
    }
    .insert(connection)
    .await?;
    // Keep each statement within SQLite's conservative 999-bind limit.
    const QUESTION_BATCH_SIZE: usize = 999 / 6;
    const CHOICE_BATCH_SIZE: usize = 999 / 4;
    let mut pending = questionnaire.questions.into_iter().enumerate().peekable();
    while pending.peek().is_some() {
        let mut questions = Vec::new();
        let mut choices = Vec::new();
        for (position, question) in pending.by_ref().take(QUESTION_BATCH_SIZE) {
            questions.push(super::entity::lms_questionnaire_questions::ActiveModel {
                retrieval_id: sea_orm::ActiveValue::Set(id.clone()),
                position: sea_orm::ActiveValue::Set(position as i64),
                prompt: sea_orm::ActiveValue::Set(question.prompt),
                description: sea_orm::ActiveValue::Set(question.description),
                required: sea_orm::ActiveValue::Set(question.required),
                kind: sea_orm::ActiveValue::Set(super::mapping::enum_text(&question.kind)?),
            });
            choices.extend(question.choices.into_iter().enumerate().map(
                |(choice_position, label)| {
                    super::entity::lms_questionnaire_question_choices::ActiveModel {
                        retrieval_id: sea_orm::ActiveValue::Set(id.clone()),
                        question_position: sea_orm::ActiveValue::Set(position as i64),
                        position: sea_orm::ActiveValue::Set(choice_position as i64),
                        label: sea_orm::ActiveValue::Set(label),
                    }
                },
            ));
        }
        super::entity::lms_questionnaire_questions::Entity::insert_many(questions)
            .exec_without_returning(connection)
            .await?;
        let mut choices = choices.into_iter().peekable();
        while choices.peek().is_some() {
            super::entity::lms_questionnaire_question_choices::Entity::insert_many(
                choices.by_ref().take(CHOICE_BATCH_SIZE),
            )
            .exec_without_returning(connection)
            .await?;
        }
    }
    Ok(())
}

pub async fn courses(
    connection: &impl sea_orm::ConnectionTrait,
) -> Result<Vec<crate::model::Course>, super::Error> {
    let retrievals = super::entity::lms_course_retrievals::Entity::find()
        .order_by_desc(super::entity::lms_course_retrievals::Column::TimestampMillis)
        .order_by_desc(super::entity::lms_course_retrievals::Column::TimestampCounter)
        .order_by_desc(super::entity::lms_course_retrievals::Column::Id)
        .all(connection)
        .await?;
    if retrievals.is_empty() {
        return Err(super::Error::Missing);
    }
    let mut latest_years = std::collections::HashSet::new();
    let mut seen = std::collections::HashSet::new();
    let mut courses = Vec::new();
    for retrieval in retrievals {
        let current = latest_years.insert(retrieval.academic_year);
        let rows = super::entity::lms_courses::Entity::find()
            .filter(super::entity::lms_courses::Column::RetrievalId.eq(&retrieval.id))
            .order_by_asc(super::entity::lms_courses::Column::Position)
            .all(connection)
            .await?;
        for row in rows {
            let new = row
                .lms_course_id
                .as_ref()
                .is_some_and(|id| seen.insert((retrieval.academic_year, id.clone())));
            if current || new {
                courses.push(row.into_course(retrieval.academic_year, !current)?);
            }
        }
    }
    Ok(courses)
}

struct MaterialPosition {
    folder: usize,
    material: usize,
}

fn is_archived_course(courses: &[crate::model::Course], course: &crate::model::CourseId) -> bool {
    courses
        .iter()
        .any(|known| known.id() == Some(course) && known.archived)
}

#[derive(sea_orm::FromQueryResult)]
struct MaterialObservation {
    #[sea_orm(nested)]
    row: super::entity::lms_course_materials::Model,
    accessible: bool,
}

impl MaterialObservation {
    fn into_material(
        self,
        course_archived: bool,
        in_latest_listing: bool,
    ) -> Result<crate::model::Material, super::Error> {
        let mut material: crate::model::Material = self.row.try_into()?;
        material.archived = course_archived || !in_latest_listing || !self.accessible;
        Ok(material)
    }

    fn restore_metadata(self, material: &mut crate::model::Material) -> Result<bool, super::Error> {
        if !self.accessible {
            return Ok(false);
        }
        let prior: crate::model::Material = self.row.try_into()?;
        material.name = prior.name;
        material.deadline = prior.deadline;
        Ok(true)
    }
}

fn material_is_accessible() -> sea_orm::Condition {
    sea_orm::Condition::all()
        .add(super::entity::lms_course_materials::Column::PublicationDeadlineKind.ne("closed"))
        .add(
            sea_orm::Condition::any()
                .add(super::entity::lms_course_materials::Column::ResourceAvailability.is_null())
                .add(
                    super::entity::lms_course_materials::Column::ResourceAvailability
                        .eq("available"),
                ),
        )
}

fn select_material_observations() -> sea_orm::Select<super::entity::lms_course_materials::Entity> {
    super::entity::lms_course_materials::Entity::find().expr_as(
        sea_orm::sea_query::Expr::from(material_is_accessible()),
        "accessible",
    )
}

fn select_course_material_retrievals()
-> sea_orm::Select<super::entity::lms_course_material_retrievals::Entity> {
    super::entity::lms_course_material_retrievals::Entity::find()
        .order_by_desc(super::entity::lms_course_material_retrievals::Column::TimestampMillis)
        .order_by_desc(super::entity::lms_course_material_retrievals::Column::TimestampCounter)
        .order_by_desc(super::entity::lms_course_material_retrievals::Column::Id)
}

pub async fn course_materials(
    connection: &impl sea_orm::ConnectionTrait,
    course: &crate::model::CourseId,
) -> Result<crate::model::CourseMaterials, super::Error> {
    let retrievals = select_course_material_retrievals()
        .filter(
            super::entity::lms_course_material_retrievals::Column::LmsCourseId.eq(course.as_ref()),
        )
        .all(connection)
        .await?;
    let latest = retrievals.first().ok_or(super::Error::Missing)?.id.clone();
    let course_archived = match courses(connection).await {
        Ok(courses) => is_archived_course(&courses, course),
        Err(super::Error::Missing) => false,
        Err(error) => return Err(error),
    };
    let mut result = crate::model::CourseMaterials {
        course_id: course.clone(),
        folders: Vec::new(),
    };
    let mut seen =
        std::collections::HashMap::<crate::model::MaterialId, Option<MaterialPosition>>::new();
    for retrieval in retrievals {
        let in_latest_listing = retrieval.id == latest;
        let folders = super::entity::lms_course_material_folders::Entity::find()
            .filter(
                super::entity::lms_course_material_folders::Column::RetrievalId.eq(&retrieval.id),
            )
            .order_by_asc(super::entity::lms_course_material_folders::Column::Position)
            .all(connection)
            .await?;
        let mut definitions = std::collections::HashMap::new();
        let mut indices = std::collections::HashMap::new();
        for folder in folders {
            let definition = crate::model::Folder {
                name: folder.name,
                class_date: super::mapping::date(folder.class_date)?,
                description_html: folder.description_html,
                materials: Vec::new(),
            };
            if in_latest_listing {
                indices.insert(folder.position, result.folders.len());
                result.folders.push(definition);
            } else {
                definitions.insert(folder.position, definition);
            }
        }
        let observations = select_material_observations()
            .filter(super::entity::lms_course_materials::Column::RetrievalId.eq(&retrieval.id))
            .order_by_asc(super::entity::lms_course_materials::Column::Position)
            .into_model::<MaterialObservation>()
            .all(connection)
            .await?;
        for observation in observations {
            let folder_position = observation.row.folder_position;
            let entry = match seen.entry(observation.row.lms_material_id.clone().into()) {
                std::collections::hash_map::Entry::Occupied(mut entry) => {
                    if let Some(position) = entry.get() {
                        let current =
                            &mut result.folders[position.folder].materials[position.material];
                        if observation.restore_metadata(current)? {
                            entry.insert(None);
                        }
                    }
                    continue;
                }
                std::collections::hash_map::Entry::Vacant(entry) => entry,
            };
            let folder_index = if let Some(index) = indices.get(&folder_position) {
                *index
            } else {
                let definition = definitions
                    .get(&folder_position)
                    .ok_or(super::Error::InvalidData("stored folder"))?;
                let index = result
                    .folders
                    .iter()
                    .position(|folder| {
                        folder.name == definition.name && folder.class_date == definition.class_date
                    })
                    .unwrap_or_else(|| {
                        result.folders.push(definition.clone());
                        result.folders.len() - 1
                    });
                indices.insert(folder_position, index);
                index
            };
            entry.insert((!observation.accessible).then(|| MaterialPosition {
                folder: folder_index,
                material: result.folders[folder_index].materials.len(),
            }));
            let mut material = observation.into_material(course_archived, in_latest_listing)?;
            if matches!(material.kind, crate::model::MaterialKind::Material { .. }) {
                material.retrieved_at = latest_resources(connection, &material.id)
                    .await?
                    .map(|row| super::mapping::timestamp(row.retrieved_at))
                    .transpose()?;
            }
            result.folders[folder_index].materials.push(material);
        }
    }
    Ok(result)
}

pub async fn find_course_for_material(
    connection: &impl sea_orm::ConnectionTrait,
    material: &crate::model::MaterialId,
) -> Result<Option<crate::model::CourseId>, super::Error> {
    let retrievals_with_material = super::entity::lms_course_materials::Entity::find()
        .select_only()
        .column(super::entity::lms_course_materials::Column::RetrievalId)
        .filter(super::entity::lms_course_materials::Column::LmsMaterialId.eq(material.as_ref()))
        .into_query();
    let retrieval = select_course_material_retrievals()
        .filter(
            super::entity::lms_course_material_retrievals::Column::Id
                .in_subquery(retrievals_with_material),
        )
        .one(connection)
        .await?;
    Ok(retrieval.map(|row| row.lms_course_id.into()))
}

async fn latest_resources(
    connection: &impl sea_orm::ConnectionTrait,
    material: &crate::model::MaterialId,
) -> Result<Option<super::entity::lms_material_resource_retrievals::Model>, super::Error> {
    Ok(
        super::entity::lms_material_resource_retrievals::Entity::find()
            .filter(
                super::entity::lms_material_resource_retrievals::Column::LmsMaterialId
                    .eq(material.as_ref()),
            )
            .order_by_desc(super::entity::lms_material_resource_retrievals::Column::TimestampMillis)
            .order_by_desc(
                super::entity::lms_material_resource_retrievals::Column::TimestampCounter,
            )
            .order_by_desc(super::entity::lms_material_resource_retrievals::Column::Id)
            .one(connection)
            .await?,
    )
}

async fn load_detail_material(
    connection: &impl sea_orm::ConnectionTrait,
    id: &crate::model::MaterialId,
    course: &crate::model::CourseId,
    course_archived: bool,
) -> Result<crate::model::Material, super::Error> {
    let latest = select_course_material_retrievals()
        .filter(
            super::entity::lms_course_material_retrievals::Column::LmsCourseId.eq(course.as_ref()),
        )
        .one(connection)
        .await?
        .ok_or(super::Error::Missing)?;
    let observations = select_material_observations()
        .join(
            sea_orm::JoinType::InnerJoin,
            super::entity::lms_course_materials::Entity::belongs_to(
                super::entity::lms_course_material_retrievals::Entity,
            )
            .from(super::entity::lms_course_materials::Column::RetrievalId)
            .to(super::entity::lms_course_material_retrievals::Column::Id)
            .into(),
        )
        .filter(super::entity::lms_course_materials::Column::LmsMaterialId.eq(id.as_ref()))
        .filter(
            super::entity::lms_course_material_retrievals::Column::LmsCourseId.eq(course.as_ref()),
        )
        .order_by_desc(super::entity::lms_course_material_retrievals::Column::TimestampMillis)
        .order_by_desc(super::entity::lms_course_material_retrievals::Column::TimestampCounter)
        .order_by_desc(super::entity::lms_course_material_retrievals::Column::Id);
    let observation = observations
        .clone()
        .into_model::<MaterialObservation>()
        .one(connection)
        .await?
        .ok_or(super::Error::Missing)?;
    let in_latest_listing = observation.row.retrieval_id == latest.id;
    let accessible = observation.accessible;
    let mut material = observation.into_material(course_archived, in_latest_listing)?;
    if !accessible
        && let Some(prior) = observations
            .filter(material_is_accessible())
            .into_model::<MaterialObservation>()
            .one(connection)
            .await?
    {
        prior.restore_metadata(&mut material)?;
    }
    Ok(material)
}

pub async fn material_detail(
    connection: &impl sea_orm::ConnectionTrait,
    id: &crate::model::MaterialId,
) -> Result<crate::model::Detail, super::Error> {
    let course_id = find_course_for_material(connection, id)
        .await?
        .ok_or(super::Error::Missing)?;
    let courses = courses(connection).await?;
    let course_archived = is_archived_course(&courses, &course_id);
    let course = courses
        .into_iter()
        .find(|course| course.id() == Some(&course_id))
        .ok_or(super::Error::Missing)?;
    let mut material = load_detail_material(connection, id, &course_id, course_archived).await?;
    let mut resources = Vec::new();
    let retrievals = super::entity::lms_material_resource_retrievals::Entity::find()
        .filter(
            super::entity::lms_material_resource_retrievals::Column::LmsMaterialId.eq(id.as_ref()),
        )
        .order_by_desc(super::entity::lms_material_resource_retrievals::Column::TimestampMillis)
        .order_by_desc(super::entity::lms_material_resource_retrievals::Column::TimestampCounter)
        .order_by_desc(super::entity::lms_material_resource_retrievals::Column::Id)
        .all(connection)
        .await?;
    if matches!(material.kind, crate::model::MaterialKind::Material { .. }) {
        if let Some(latest) = retrievals.first() {
            material.retrieved_at = Some(super::mapping::timestamp(latest.retrieved_at)?);
        } else if !material.archived {
            return Err(super::Error::Missing);
        }
    }
    let saved = super::entity::lms_saved_files::Entity::find()
        .filter(super::entity::lms_saved_files::Column::LmsMaterialId.eq(id.as_ref()))
        .all(connection)
        .await?
        .into_iter()
        .map(|row| {
            Ok((
                row.lms_resource_id.clone(),
                crate::model::SavedFile::try_from(row)?,
            ))
        })
        .collect::<Result<std::collections::HashMap<_, _>, super::Error>>()?;
    let mut seen = std::collections::HashSet::new();
    for (index, retrieval) in retrievals.into_iter().enumerate() {
        let rows = super::entity::lms_material_resources::Entity::find()
            .filter(super::entity::lms_material_resources::Column::RetrievalId.eq(retrieval.id))
            .order_by_asc(super::entity::lms_material_resources::Column::Position)
            .all(connection)
            .await?;
        for row in rows {
            if !seen.insert(row.lms_resource_id.clone()) {
                continue;
            }
            let mut resource: crate::model::Resource = row.try_into()?;
            resource.archived = material.archived || index != 0;
            if matches!(resource.content, crate::model::ResourceContent::File { .. }) {
                resource.saved_file = saved.get(resource.id.as_ref()).cloned();
            }
            resources.push(resource);
        }
    }
    let mut detail = crate::model::Detail {
        course,
        material,
        resources,
        report: None,
        test_overview: None,
        questionnaire: None,
        content_archived: false,
    };
    match detail.material.kind {
        crate::model::MaterialKind::Report { .. } => {
            detail.report = super::entity::lms_report_details::Entity::find()
                .filter(super::entity::lms_report_details::Column::LmsMaterialId.eq(id.as_ref()))
                .order_by_desc(super::entity::lms_report_details::Column::TimestampMillis)
                .order_by_desc(super::entity::lms_report_details::Column::TimestampCounter)
                .order_by_desc(super::entity::lms_report_details::Column::Id)
                .one(connection)
                .await?
                .map(TryInto::try_into)
                .transpose()?;
        }
        crate::model::MaterialKind::Test { .. } => {
            detail.test_overview = super::entity::lms_test_overviews::Entity::find()
                .filter(super::entity::lms_test_overviews::Column::LmsMaterialId.eq(id.as_ref()))
                .order_by_desc(super::entity::lms_test_overviews::Column::TimestampMillis)
                .order_by_desc(super::entity::lms_test_overviews::Column::TimestampCounter)
                .order_by_desc(super::entity::lms_test_overviews::Column::Id)
                .one(connection)
                .await?
                .map(TryInto::try_into)
                .transpose()?;
        }
        crate::model::MaterialKind::Questionnaire { .. } => {
            detail.questionnaire = latest_questionnaire(connection, id).await?;
        }
        _ => (),
    }
    detail.content_archived = (detail.material.archived
        || !detail.material.material_link_available)
        && (detail.report.is_some()
            || detail.test_overview.is_some()
            || detail.questionnaire.is_some());
    Ok(detail)
}

async fn latest_questionnaire(
    connection: &impl sea_orm::ConnectionTrait,
    id: &crate::model::MaterialId,
) -> Result<Option<crate::model::Questionnaire>, super::Error> {
    let Some(row) = super::entity::lms_questionnaires::Entity::find()
        .filter(super::entity::lms_questionnaires::Column::LmsMaterialId.eq(id.as_ref()))
        .order_by_desc(super::entity::lms_questionnaires::Column::TimestampMillis)
        .order_by_desc(super::entity::lms_questionnaires::Column::TimestampCounter)
        .order_by_desc(super::entity::lms_questionnaires::Column::Id)
        .one(connection)
        .await?
    else {
        return Ok(None);
    };
    let questions = super::entity::lms_questionnaire_questions::Entity::find()
        .find_with_related(super::entity::lms_questionnaire_question_choices::Entity)
        .filter(super::entity::lms_questionnaire_questions::Column::RetrievalId.eq(&row.id))
        .order_by_asc(super::entity::lms_questionnaire_questions::Column::Position)
        .order_by_asc(super::entity::lms_questionnaire_question_choices::Column::Position)
        .all(connection)
        .await?
        .into_iter()
        .map(|(question, choices)| {
            Ok(crate::model::QuestionnaireQuestion {
                prompt: question.prompt,
                description: question.description,
                required: question.required,
                kind: super::mapping::parse_enum(question.kind)?,
                choices: choices.into_iter().map(|choice| choice.label).collect(),
            })
        })
        .collect::<Result<_, super::Error>>()?;
    Ok(Some(row.into_questionnaire(questions)?))
}

#[tokio::test]
async fn questionnaire_batches_preserve_question_and_choice_order() {
    use sea_orm::TransactionTrait as _;

    let store = super::Store::open("sqlite::memory:").await.unwrap();
    let material = "QUE1".to_owned().into();
    let questions: Vec<_> = (0..170)
        .map(|position| crate::model::QuestionnaireQuestion {
            prompt: format!("Question {position}"),
            description: (position % 2 == 0).then(|| "Pick one".into()),
            required: position % 2 == 0,
            kind: crate::model::QuestionnaireQuestionKind::SingleChoice,
            choices: (0..if position == 0 { 260 } else { 2 })
                .map(|choice| format!("Choice {}", choice % 259))
                .collect(),
        })
        .collect();
    let expected = serde_json::to_value(&questions).unwrap();
    let transaction = store.connection.begin().await.unwrap();
    insert_questionnaire(
        &transaction,
        &super::next_timestamp(&transaction).await.unwrap(),
        &material,
        crate::model::Questionnaire {
            status: crate::model::QuestionnaireStatus::Unanswered,
            opens_at: None,
            closes_at: None,
            results_available_at: None,
            anonymous: None,
            correction: crate::model::Correction::Unknown,
            questions,
            retrieved_at: None,
        },
    )
    .await
    .unwrap();
    transaction.commit().await.unwrap();
    let actual = latest_questionnaire(&store.connection, &material)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(serde_json::to_value(actual.questions).unwrap(), expected);
}

pub async fn saved_file(
    connection: &impl sea_orm::ConnectionTrait,
    material: &crate::model::MaterialId,
    resource: &crate::model::ResourceId,
) -> Result<crate::model::SavedFile, super::Error> {
    super::entity::lms_saved_files::Entity::find_by_id((
        material.as_ref().to_owned(),
        resource.as_ref().to_owned(),
    ))
    .one(connection)
    .await?
    .ok_or(super::Error::Missing)?
    .try_into()
}

pub async fn replace_saved_file(
    connection: &sea_orm::DatabaseTransaction,
    timestamp: super::Timestamp,
    retrieval: super::ResourceRetrieval,
    resource: &crate::model::ResourceId,
    file: &crate::model::SavedFile,
) -> Result<Option<crate::model::SavedFile>, super::Error> {
    let previous = super::entity::lms_saved_files::Entity::find_by_id((
        retrieval.material_id.as_ref().to_owned(),
        resource.as_ref().to_owned(),
    ))
    .one(connection)
    .await?
    .map(TryInto::try_into)
    .transpose()?;
    super::entity::lms_saved_files::Entity::insert(super::entity::lms_saved_files::ActiveModel {
        lms_material_id: sea_orm::ActiveValue::Set(retrieval.material_id.as_ref().to_owned()),
        lms_resource_id: sea_orm::ActiveValue::Set(resource.as_ref().to_owned()),
        content_hash: sea_orm::ActiveValue::Set(file.content_hash.as_ref().to_owned()),
        original_filename: sea_orm::ActiveValue::Set(file.original_filename.clone()),
        original_size: sea_orm::ActiveValue::Set(
            i64::try_from(file.original_size)
                .map_err(|_| super::Error::InvalidData("file size"))?,
        ),
        resource_retrieval_id: sea_orm::ActiveValue::Set(retrieval.id),
        timestamp_millis: sea_orm::ActiveValue::Set(timestamp.logical_millis),
        timestamp_counter: sea_orm::ActiveValue::Set(timestamp.logical_counter),
    })
    .on_conflict(
        sea_orm::sea_query::OnConflict::columns([
            super::entity::lms_saved_files::Column::LmsMaterialId,
            super::entity::lms_saved_files::Column::LmsResourceId,
        ])
        .update_columns([
            super::entity::lms_saved_files::Column::ContentHash,
            super::entity::lms_saved_files::Column::OriginalFilename,
            super::entity::lms_saved_files::Column::OriginalSize,
            super::entity::lms_saved_files::Column::ResourceRetrievalId,
            super::entity::lms_saved_files::Column::TimestampMillis,
            super::entity::lms_saved_files::Column::TimestampCounter,
        ])
        .to_owned(),
    )
    .exec(connection)
    .await?;
    Ok(previous)
}

pub async fn references_content(
    connection: &impl sea_orm::ConnectionTrait,
    hash: &crate::model::ContentHash,
) -> Result<bool, super::Error> {
    Ok(super::entity::lms_saved_files::Entity::find()
        .filter(super::entity::lms_saved_files::Column::ContentHash.eq(hash.as_ref()))
        .one(connection)
        .await?
        .is_some())
}
