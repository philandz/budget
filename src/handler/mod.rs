use std::sync::Arc;
use tonic::{Request, Response, Status};

use crate::manager::biz::portfolio::biz::PortfolioBiz;
use crate::manager::biz::BudgetBiz;
use crate::manager::validate;
use crate::pb::service::budget::{
    budget_service_server::BudgetService, AddBudgetMemberRequest, AddBudgetMemberResponse,
    AddPriceSnapshotRequest, BudgetRole, BudgetType, CheckRoleRequest, CheckRoleResponse,
    CreateBudgetRequest, CreateBudgetResponse, CreateInvestAssetRequest, DeleteBudgetRequest,
    DeleteBudgetResponse, DeleteInvestAssetRequest, DeleteInvestAssetResponse,
    ForceCloseBudgetRequest, ForceCloseBudgetResponse, GetBudgetAdminRequest,
    GetBudgetAdminResponse, GetBudgetRequest, GetBudgetResponse, GetBudgetStatusRequest,
    GetBudgetStatusResponse, GetBurnRateRequest, GetBurnRateResponse,
    GetInvestPortfolioSummaryRequest, GetLatestPriceSnapshotRequest, GetRolloverPolicyRequest,
    GetRolloverPolicyResponse, InvestAsset, InvestPortfolioSummary, ListBudgetMembersAdminRequest,
    ListBudgetMembersAdminResponse, ListBudgetMembersRequest, ListBudgetMembersResponse,
    ListBudgetsAdminRequest, ListBudgetsAdminResponse, ListBudgetsRequest, ListBudgetsResponse,
    ListInvestAssetsRequest, ListInvestAssetsResponse, ListPriceSnapshotsRequest,
    ListPriceSnapshotsResponse, ListTemplatesRequest, ListTemplatesResponse, PortfolioSnapshot,
    PriceSnapshot, RefreshPortfolioRequest, RefreshPortfolioResponse, RemoveBudgetMemberRequest,
    RemoveBudgetMemberResponse, SetBudgetStatusRequest, SetBudgetStatusResponse,
    SetEnvelopeLimitRequest, SetEnvelopeLimitResponse, SetRolloverPolicyRequest,
    SetRolloverPolicyResponse, UpdateBudgetMemberRoleRequest, UpdateBudgetMemberRoleResponse,
    UpdateBudgetRequest, UpdateBudgetResponse, UpdateInvestAssetRequest,
};

pub struct BudgetHandler {
    biz: Arc<BudgetBiz>,
    portfolio_biz: Arc<PortfolioBiz>,
}

impl BudgetHandler {
    pub fn new(biz: Arc<BudgetBiz>, portfolio_biz: Arc<PortfolioBiz>) -> Self {
        Self { biz, portfolio_biz }
    }
}

#[tonic::async_trait]
impl BudgetService for BudgetHandler {
    async fn create_budget(
        &self,
        request: Request<CreateBudgetRequest>,
    ) -> Result<Response<CreateBudgetResponse>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let req = request.into_inner();
        let budget_type = BudgetType::try_from(req.budget_type).unwrap_or(BudgetType::Standard);
        // validate before creating so a bad value never leaves a half-configured budget
        validate::period_settings(req.period_start_day, req.timezone.as_deref())?;
        let mut budget = self
            .biz
            .create_budget(
                &user_id,
                &req.org_id,
                &req.name,
                budget_type,
                &req.currency,
                if req.template_id.is_empty() {
                    None
                } else {
                    Some(&req.template_id)
                },
            )
            .await?;
        self.biz
            .seed_new_budget(
                &user_id,
                &budget,
                if req.template_id.is_empty() {
                    None
                } else {
                    Some(&req.template_id)
                },
                &req.locale,
                req.expected_income,
            )
            .await;
        if req.period_start_day.is_some() || req.timezone.is_some() {
            let id = budget
                .base
                .as_ref()
                .map(|b| b.id.clone())
                .unwrap_or_default();
            self.biz
                .apply_period(&user_id, &id, req.period_start_day, req.timezone.as_deref())
                .await?;
            if let Some(d) = req.period_start_day {
                budget.period_start_day = d;
            }
            if let Some(tz) = req.timezone.clone().filter(|t| !t.trim().is_empty()) {
                budget.timezone = tz;
            }
        }
        Ok(Response::new(CreateBudgetResponse {
            budget: Some(budget),
        }))
    }

    async fn get_budget(
        &self,
        request: Request<GetBudgetRequest>,
    ) -> Result<Response<GetBudgetResponse>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let budget = self
            .biz
            .get_budget(&user_id, &req.budget_id, user_type.as_deref())
            .await?;
        Ok(Response::new(GetBudgetResponse {
            budget: Some(budget),
        }))
    }

    async fn get_budget_admin(
        &self,
        request: Request<GetBudgetAdminRequest>,
    ) -> Result<Response<GetBudgetAdminResponse>, Status> {
        let req = request.into_inner();
        let budget = self.biz.get_budget_admin(&req.budget_id).await?;
        Ok(Response::new(GetBudgetAdminResponse {
            budget: Some(budget),
        }))
    }

    async fn list_budget_members_admin(
        &self,
        request: Request<ListBudgetMembersAdminRequest>,
    ) -> Result<Response<ListBudgetMembersAdminResponse>, Status> {
        let bearer = request
            .metadata()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string())
            .ok_or_else(|| tonic::Status::unauthenticated("Missing bearer token"))?;
        let req = request.into_inner();
        let members = self.biz.list_members_admin(&req.budget_id, &bearer).await?;
        Ok(Response::new(ListBudgetMembersAdminResponse { members }))
    }

    async fn update_budget(
        &self,
        request: Request<UpdateBudgetRequest>,
    ) -> Result<Response<UpdateBudgetResponse>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        validate::budget_name(&req.name)?;
        // Unspecified/unknown means "keep the current type" (it is immutable).
        let budget_type = BudgetType::try_from(req.budget_type).unwrap_or(BudgetType::Unspecified);
        validate::period_settings(req.period_start_day, req.timezone.as_deref())?;
        let mut budget = self
            .biz
            .update_budget(
                &user_id,
                &req.budget_id,
                &req.name,
                budget_type,
                req.is_private,
                user_type.as_deref(),
            )
            .await?;
        if req.period_start_day.is_some() || req.timezone.is_some() {
            self.biz
                .apply_period(
                    &user_id,
                    &req.budget_id,
                    req.period_start_day,
                    req.timezone.as_deref(),
                )
                .await?;
            if let Some(d) = req.period_start_day {
                budget.period_start_day = d;
            }
            if let Some(tz) = req.timezone.clone().filter(|t| !t.trim().is_empty()) {
                budget.timezone = tz;
            }
        }
        Ok(Response::new(UpdateBudgetResponse {
            budget: Some(budget),
        }))
    }

    async fn delete_budget(
        &self,
        request: Request<DeleteBudgetRequest>,
    ) -> Result<Response<DeleteBudgetResponse>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        self.biz
            .delete_budget(&user_id, &req.budget_id, user_type.as_deref())
            .await?;
        Ok(Response::new(DeleteBudgetResponse { success: true }))
    }

    async fn force_close_budget(
        &self,
        request: Request<ForceCloseBudgetRequest>,
    ) -> Result<Response<ForceCloseBudgetResponse>, Status> {
        let req = request.into_inner();
        let budget = self.biz.force_close_budget(&req.budget_id).await?;
        Ok(Response::new(ForceCloseBudgetResponse {
            budget: Some(budget),
        }))
    }

    async fn set_budget_status(
        &self,
        request: Request<SetBudgetStatusRequest>,
    ) -> Result<Response<SetBudgetStatusResponse>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let req = request.into_inner();
        let budget = self
            .biz
            .set_budget_status(&user_id, &req.budget_id, &req.status)
            .await?;
        Ok(Response::new(SetBudgetStatusResponse {
            budget: Some(budget),
        }))
    }

    async fn get_budget_status(
        &self,
        request: Request<GetBudgetStatusRequest>,
    ) -> Result<Response<GetBudgetStatusResponse>, Status> {
        let req = request.into_inner();
        // Status + type only: this RPC is on the write-guard path, so it must
        // not depend on the Entry service.
        let (status, budget_type) = self.biz.get_budget_status(&req.budget_id).await?;
        Ok(Response::new(GetBudgetStatusResponse {
            status,
            // The generated field is the enum's i32 discriminant.
            budget_type: budget_type as i32,
        }))
    }

    async fn list_budgets(
        &self,
        request: Request<ListBudgetsRequest>,
    ) -> Result<Response<ListBudgetsResponse>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let req = request.into_inner();
        let params = req.params.unwrap_or_default();
        let (budgets, meta) = self
            .biz
            .list_budgets_paged(&user_id, &req.org_id, params)
            .await?;
        Ok(Response::new(ListBudgetsResponse {
            budgets,
            meta: Some(meta),
        }))
    }

    async fn delete_org_budgets_admin(
        &self,
        request: Request<crate::pb::service::budget::DeleteOrgBudgetsAdminRequest>,
    ) -> Result<Response<crate::pb::service::budget::DeleteOrgBudgetsAdminResponse>, Status> {
        validate::user_id_from_metadata(request.metadata())?;
        if validate::user_type_from_metadata(request.metadata()).as_deref() != Some("super_admin") {
            return Err(Status::permission_denied("Super admin permission required"));
        }
        let req = request.into_inner();
        let deleted = self.biz.delete_org_budgets_admin(&req.org_id).await?;
        Ok(Response::new(
            crate::pb::service::budget::DeleteOrgBudgetsAdminResponse { deleted },
        ))
    }

    async fn count_org_budgets_admin(
        &self,
        request: Request<crate::pb::service::budget::DeleteOrgBudgetsAdminRequest>,
    ) -> Result<Response<crate::pb::service::budget::CountOrgBudgetsAdminResponse>, Status> {
        validate::user_id_from_metadata(request.metadata())?;
        if validate::user_type_from_metadata(request.metadata()).as_deref() != Some("super_admin") {
            return Err(Status::permission_denied("Super admin permission required"));
        }
        let req = request.into_inner();
        let (budgets, members) = self.biz.count_org_budgets_admin(&req.org_id).await?;
        Ok(Response::new(
            crate::pb::service::budget::CountOrgBudgetsAdminResponse { budgets, members },
        ))
    }

    async fn list_budgets_admin(
        &self,
        request: Request<ListBudgetsAdminRequest>,
    ) -> Result<Response<ListBudgetsAdminResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        // Platform-wide listing: super admins only. `x-user-type` is set by the
        // gateway from a verified token.
        if validate::user_type_from_metadata(request.metadata()).as_deref() != Some("super_admin") {
            return Err(Status::permission_denied("Super admin permission required"));
        }
        let req = request.into_inner();
        let (budgets, total) = self
            .biz
            .list_budgets_admin(
                &caller_id,
                &req.org_id,
                &req.budget_type,
                &req.name_search,
                req.page,
                req.page_size,
            )
            .await?;
        Ok(Response::new(ListBudgetsAdminResponse { budgets, total }))
    }

    async fn check_role(
        &self,
        request: Request<CheckRoleRequest>,
    ) -> Result<Response<CheckRoleResponse>, Status> {
        let _caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let (role, is_member) = self
            .biz
            .check_role(&req.user_id, &req.budget_id, user_type.as_deref())
            .await?;
        // Budget context for callers that need it (entry transfers). Only for members,
        // so a non-member learns nothing about the budget.
        let (org_id, currency, budget_type, name, period_start_day, timezone) = if is_member {
            match self.biz.repo.get_budget_by_id(&req.budget_id).await {
                Ok(b) => (
                    b.org_id.clone(),
                    b.currency.clone(),
                    crate::converters::budget_type_from_db(&b.budget_type) as i32,
                    b.name.clone(),
                    b.period_start_day.unwrap_or(1),
                    b.timezone
                        .clone()
                        .unwrap_or_else(|| validate::DEFAULT_TIMEZONE.to_string()),
                ),
                Err(_) => Default::default(),
            }
        } else {
            Default::default()
        };
        Ok(Response::new(CheckRoleResponse {
            role: role as i32,
            is_member,
            org_id,
            currency,
            budget_type,
            name,
            period_start_day,
            timezone,
        }))
    }

    async fn add_budget_member(
        &self,
        request: Request<AddBudgetMemberRequest>,
    ) -> Result<Response<AddBudgetMemberResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let system_actor = request
            .metadata()
            .get("x-system-actor")
            .and_then(|v| v.to_str().ok())
            .map(|s| s == "true")
            .unwrap_or(false);
        let req = request.into_inner();
        let role = BudgetRole::try_from(req.role).unwrap_or(BudgetRole::Viewer);
        let member = self
            .biz
            .add_member(
                &caller_id,
                &req.budget_id,
                &req.user_id,
                role,
                user_type.as_deref(),
                system_actor,
            )
            .await?;
        Ok(Response::new(AddBudgetMemberResponse {
            member: Some(member),
        }))
    }

    async fn update_budget_member_role(
        &self,
        request: Request<UpdateBudgetMemberRoleRequest>,
    ) -> Result<Response<UpdateBudgetMemberRoleResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let role = BudgetRole::try_from(req.role).unwrap_or(BudgetRole::Viewer);
        let member = self
            .biz
            .update_member_role(
                &caller_id,
                &req.budget_id,
                &req.user_id,
                role,
                user_type.as_deref(),
            )
            .await?;
        Ok(Response::new(UpdateBudgetMemberRoleResponse {
            member: Some(member),
        }))
    }

    async fn remove_budget_member(
        &self,
        request: Request<RemoveBudgetMemberRequest>,
    ) -> Result<Response<RemoveBudgetMemberResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        self.biz
            .remove_member(
                &caller_id,
                &req.budget_id,
                &req.user_id,
                user_type.as_deref(),
            )
            .await?;
        Ok(Response::new(RemoveBudgetMemberResponse { success: true }))
    }

    async fn list_budget_members(
        &self,
        request: Request<ListBudgetMembersRequest>,
    ) -> Result<Response<ListBudgetMembersResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let bearer = request
            .metadata()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string())
            .ok_or_else(|| tonic::Status::unauthenticated("Missing bearer token"))?;
        let req = request.into_inner();
        let members = self
            .biz
            .list_members(&caller_id, &req.budget_id, user_type.as_deref(), &bearer)
            .await?;
        Ok(Response::new(ListBudgetMembersResponse { members }))
    }

    async fn set_envelope_limit(
        &self,
        request: Request<SetEnvelopeLimitRequest>,
    ) -> Result<Response<SetEnvelopeLimitResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        validate::envelope_limit(req.monthly_limit)?;
        let envelope = self
            .biz
            .set_envelope_limit(
                &caller_id,
                &req.budget_id,
                req.monthly_limit,
                user_type.as_deref(),
            )
            .await?;
        Ok(Response::new(SetEnvelopeLimitResponse {
            envelope: Some(envelope),
        }))
    }

    async fn get_burn_rate(
        &self,
        request: Request<GetBurnRateRequest>,
    ) -> Result<Response<GetBurnRateResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let envelope = self
            .biz
            .get_burn_rate(&caller_id, &req.budget_id, user_type.as_deref())
            .await?;
        Ok(Response::new(GetBurnRateResponse {
            envelope: Some(envelope),
        }))
    }

    async fn set_rollover_policy(
        &self,
        request: Request<SetRolloverPolicyRequest>,
    ) -> Result<Response<SetRolloverPolicyResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let policy = validate::rollover_policy(req.policy)?;
        let policy = self
            .biz
            .set_rollover_policy(&caller_id, &req.budget_id, policy, user_type.as_deref())
            .await?;
        Ok(Response::new(SetRolloverPolicyResponse {
            policy: policy as i32,
        }))
    }

    async fn get_rollover_policy(
        &self,
        request: Request<GetRolloverPolicyRequest>,
    ) -> Result<Response<GetRolloverPolicyResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let policy = self
            .biz
            .get_rollover_policy(&caller_id, &req.budget_id, user_type.as_deref())
            .await?;
        Ok(Response::new(GetRolloverPolicyResponse {
            policy: policy as i32,
        }))
    }

    async fn list_templates(
        &self,
        _request: Request<ListTemplatesRequest>,
    ) -> Result<Response<ListTemplatesResponse>, Status> {
        let templates = self.biz.list_templates().await?;
        Ok(Response::new(ListTemplatesResponse { templates }))
    }

    // -----------------------------------------------------------------------
    // Invest assets
    // -----------------------------------------------------------------------

    async fn create_invest_asset(
        &self,
        request: Request<CreateInvestAssetRequest>,
    ) -> Result<Response<InvestAsset>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let asset = self
            .biz
            .create_invest_asset(&user_id, &req, user_type.as_deref())
            .await?;
        Ok(Response::new(asset))
    }

    async fn update_invest_asset(
        &self,
        request: Request<UpdateInvestAssetRequest>,
    ) -> Result<Response<InvestAsset>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let asset_id = req.asset_id.clone();
        let asset = self
            .biz
            .update_invest_asset(&user_id, &asset_id, &req, user_type.as_deref())
            .await?;
        Ok(Response::new(asset))
    }

    async fn delete_invest_asset(
        &self,
        request: Request<DeleteInvestAssetRequest>,
    ) -> Result<Response<DeleteInvestAssetResponse>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        self.biz
            .delete_invest_asset(&user_id, &req.asset_id, user_type.as_deref())
            .await?;
        Ok(Response::new(DeleteInvestAssetResponse { success: true }))
    }

    async fn list_invest_assets(
        &self,
        request: Request<ListInvestAssetsRequest>,
    ) -> Result<Response<ListInvestAssetsResponse>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let assets = self
            .biz
            .list_invest_assets(&user_id, &req.budget_id, user_type.as_deref())
            .await?;
        Ok(Response::new(ListInvestAssetsResponse { assets }))
    }

    async fn get_invest_portfolio_summary(
        &self,
        request: Request<GetInvestPortfolioSummaryRequest>,
    ) -> Result<Response<InvestPortfolioSummary>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let summary = self
            .biz
            .get_invest_portfolio_summary(&user_id, &req.budget_id, user_type.as_deref())
            .await?;
        Ok(Response::new(summary))
    }

    async fn refresh_portfolio(
        &self,
        request: Request<RefreshPortfolioRequest>,
    ) -> Result<Response<RefreshPortfolioResponse>, Status> {
        let caller_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let portfolio_snapshot = self
            .portfolio_biz
            .refresh_portfolio(&caller_id, &req.budget_id, user_type.as_deref())
            .await?;
        // Map from portfolio-proto PortfolioSnapshot to budget-proto PortfolioSnapshot.
        let snapshot = PortfolioSnapshot {
            budget_id: portfolio_snapshot.budget_id,
            total_current_value: portfolio_snapshot.total_current_value,
            total_open_cost_basis: portfolio_snapshot.total_open_cost_basis,
            total_realized_pnl: portfolio_snapshot.total_realized_pnl,
            total_unrealized_pnl: portfolio_snapshot.total_unrealized_pnl,
            total_return_pct: portfolio_snapshot.total_return_pct,
            currency: portfolio_snapshot.currency,
        };
        Ok(Response::new(RefreshPortfolioResponse {
            snapshot: Some(snapshot),
        }))
    }

    async fn add_price_snapshot(
        &self,
        request: Request<AddPriceSnapshotRequest>,
    ) -> Result<Response<PriceSnapshot>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let snap = self
            .biz
            .add_price_snapshot(
                &user_id,
                &req.asset_id,
                req.price,
                &req.snapshot_date,
                user_type.as_deref(),
            )
            .await?;
        Ok(Response::new(snap))
    }

    async fn get_latest_price_snapshot(
        &self,
        request: Request<GetLatestPriceSnapshotRequest>,
    ) -> Result<Response<PriceSnapshot>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let snap = self
            .biz
            .get_latest_price_snapshot(&user_id, &req.asset_id, user_type.as_deref())
            .await?;
        Ok(Response::new(snap))
    }

    async fn list_price_snapshots(
        &self,
        request: Request<ListPriceSnapshotsRequest>,
    ) -> Result<Response<ListPriceSnapshotsResponse>, Status> {
        let user_id = validate::user_id_from_metadata(request.metadata())?;
        let user_type = validate::user_type_from_metadata(request.metadata());
        let req = request.into_inner();
        let limit = if req.limit <= 0 { 90 } else { req.limit };
        let snapshots = self
            .biz
            .list_price_snapshots(&user_id, &req.asset_id, limit, user_type.as_deref())
            .await?;
        Ok(Response::new(ListPriceSnapshotsResponse { snapshots }))
    }
}

pub mod debt;
pub mod portfolio;
