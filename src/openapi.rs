use utoipa::OpenApi;

use crate::modules::entitlements::{
    contracts::{
        CheckEntitlementRequest, CheckEntitlementResponse, ReleaseCreditRequest,
        ReservationResponse, ReservationStatus, ReservedCreditRequest, SettleCreditRequest,
    },
    routes,
};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Metering Service API",
        version = "0.1.0",
        description = "Usage metering, entitlements, and credit ledger API"
    ),
    tags(
        (name = "entitlements", description = "Pre-flight checks, credit holds, settlements, and releases")
    ),
    paths(
        routes::check,
        routes::reserve,
        routes::settle,
        routes::release,
    ),
    components(
        schemas(
            ReservationStatus,
            CheckEntitlementRequest,
            CheckEntitlementResponse,
            ReservedCreditRequest,
            SettleCreditRequest,
            ReleaseCreditRequest,
            ReservationResponse,
        )
    )
)]
pub struct ApiDoc;
