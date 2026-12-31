/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.expr.lit.*;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstLit;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LineNumberUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralTypeUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.TypeGuardUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Main processor for expression AST nodes, delegates to specialized processors.
 */
public final class ExpressionProcessor extends BaseAstProcessor<ISwc4jAstExpr> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static boolean isIntOnStack(String type) {
        return ConstantJavaType.ABBR_BOOLEAN.equals(type) || ConstantJavaType.ABBR_BYTE.equals(type)
                || ConstantJavaType.ABBR_CHARACTER.equals(type) || ConstantJavaType.ABBR_SHORT.equals(type)
                || ConstantJavaType.ABBR_INTEGER.equals(type);
    }

    private static boolean isShortCircuit(Swc4jAstBinaryOp op) {
        return op == Swc4jAstBinaryOp.LogicalAnd || op == Swc4jAstBinaryOp.LogicalOr
                || op == Swc4jAstBinaryOp.NullishCoalescing;
    }

    /**
     * Check that the members of an object without a class fit the interface that it is used as.
     */
    private void checkMembers(ISwc4jAstExpr expr, String type, String targetType) throws Swc4jByteCodeCompilerException {
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(type)
                || ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_MAP)) {
            GenericTypeInfo.ElementType elementType = compiler.getTypeResolver().inferElementType(expr);
            String name = elementType.isKind(GenericTypeInfo.Kind.OBJECT) ? compiler.getInterfaceAdapterResolver()
                    .findUnfittingMember(elementType.genericTypeInfo(), targetType) : null;
            if (name != null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), expr, "The object cannot be converted to "
                        + TypeConversionUtils.descriptorToTypeName(targetType) + ", because the type "
                        + TypeConversionUtils.descriptorToTypeName(
                        elementType.genericTypeInfo().getComparedMembers().get(name).type())
                        + " of its member " + name + " does not fit");
            }
        }
    }

    /**
     * Generate an expression. The type info is the contract for the value on the stack: the value is converted to
     * it. Without a type info, the value has the type that the type resolver infers for the expression.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param expr           the expression
     * @param returnTypeInfo the type that the value needs to have, or null
     * @throws Swc4jByteCodeCompilerException if the expression is not supported or its value cannot be converted
     */
    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        generateConverted(code, classWriter, expr, returnTypeInfo);
    }

    /**
     * Generate an expression for an operation that accepts all types and decides about its result at runtime.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param expr        the expression
     * @return the type descriptor of the value
     * @throws Swc4jByteCodeCompilerException if the expression has no value
     */
    public String generateAnyValue(CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        boolean isEntered = TypeGuardUtils.enterOperands(compiler, expr);
        String type = generateValue(code, classWriter, expr, null);
        if (isEntered) {
            TypeGuardUtils.exit(compiler);
        }
        return type;
    }

    private void generateByType(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (!(expr instanceof ISwc4jAstLit)) {
            LineNumberUtils.setLineNumber(compiler, code, expr);
        }
        if (expr instanceof Swc4jAstTsAsExpr tsAsExpr) {
            compiler.getTsAsExpressionProcessor().generate(code, classWriter, tsAsExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            compiler.getTsNonNullExpressionProcessor().generate(code, classWriter, tsNonNullExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsTypeAssertion tsTypeAssertion) {
            compiler.getTsTypeAssertionExpressionProcessor().generate(code, classWriter, tsTypeAssertion, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsConstAssertion tsConstAssertion) {
            compiler.getTsConstAssertionExpressionProcessor().generate(code, classWriter, tsConstAssertion, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsSatisfiesExpr tsSatisfiesExpr) {
            compiler.getTsSatisfiesExpressionProcessor().generate(code, classWriter, tsSatisfiesExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsInstantiation tsInstantiation) {
            compiler.getTsInstantiationExpressionProcessor().generate(code, classWriter, tsInstantiation, returnTypeInfo);
        } else if (expr instanceof Swc4jAstStr str) {
            compiler.getStringLiteralProcessor().generate(code, classWriter, str, returnTypeInfo);
        } else if (expr instanceof Swc4jAstNumber number) {
            compiler.getNumberLiteralProcessor().generate(code, classWriter, number, returnTypeInfo);
        } else if (expr instanceof Swc4jAstBigInt bigInt) {
            compiler.getBigIntLiteralProcessor().generate(code, classWriter, bigInt, returnTypeInfo);
        } else if (expr instanceof Swc4jAstBool bool) {
            compiler.getBoolLiteralProcessor().generate(code, classWriter, bool, returnTypeInfo);
        } else if (expr instanceof Swc4jAstNull nullLit) {
            compiler.getNullLiteralProcessor().generate(code, classWriter, nullLit, returnTypeInfo);
        } else if (expr instanceof Swc4jAstRegex regex) {
            compiler.getRegexLiteralProcessor().generate(code, classWriter, regex, returnTypeInfo);
        } else if (expr instanceof Swc4jAstArrayLit arrayLit) {
            compiler.getArrayLiteralProcessor().generate(code, classWriter, arrayLit, returnTypeInfo);
        } else if (expr instanceof Swc4jAstObjectLit objectLit) {
            compiler.getObjectLiteralProcessor().generate(code, classWriter, objectLit, returnTypeInfo);
        } else if (expr instanceof Swc4jAstIdent ident) {
            compiler.getIdentifierProcessor().generate(code, classWriter, ident, returnTypeInfo);
        } else if (expr instanceof Swc4jAstMemberExpr memberExpr) {
            compiler.getMemberExpressionProcessor().generate(code, classWriter, memberExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstCallExpr callExpr) {
            compiler.getCallExpressionProcessor().generate(code, classWriter, callExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstNewExpr newExpr) {
            compiler.getNewExpressionProcessor().generate(code, classWriter, newExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstAssignExpr assignExpr) {
            compiler.getAssignExpressionProcessor().generate(code, classWriter, assignExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstBinExpr binExpr) {
            compiler.getBinaryExpressionProcessor().generate(code, classWriter, binExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstUnaryExpr unaryExpr) {
            compiler.getUnaryExpressionProcessor().generate(code, classWriter, unaryExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstUpdateExpr updateExpr) {
            compiler.getUpdateExpressionProcessor().generate(code, classWriter, updateExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstOptChainExpr optChainExpr) {
            compiler.getOptionalChainExpressionProcessor().generate(code, classWriter, optChainExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstCondExpr condExpr) {
            compiler.getConditionalExpressionProcessor().generate(code, classWriter, condExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstParenExpr parenExpr) {
            compiler.getParenExpressionProcessor().generate(code, classWriter, parenExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstSeqExpr seqExpr) {
            compiler.getSeqExpressionProcessor().generate(code, classWriter, seqExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstThisExpr thisExpr) {
            compiler.getThisExpressionProcessor().generate(code, classWriter, thisExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstSuperPropExpr superPropExpr) {
            ValueLocation.of(compiler, superPropExpr).generateValue(code, classWriter);
        } else if (expr instanceof Swc4jAstArrowExpr arrowExpr) {
            compiler.getArrowExpressionProcessor().generate(code, classWriter, arrowExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstFnExpr fnExpr) {
            compiler.getFunctionExpressionProcessor().generate(code, classWriter, fnExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstClassExpr classExpr) {
            compiler.getClassExpressionProcessor().generate(code, classWriter, classExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTpl tpl) {
            compiler.getTemplateLiteralProcessor().generate(code, classWriter, tpl, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTaggedTpl taggedTpl) {
            compiler.getTaggedTemplateLiteralProcessor().generate(code, classWriter, taggedTpl, returnTypeInfo);
        } else {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), expr,
                    "The expression is not supported: " + AstUtils.getSourceText(compiler, expr));
        }
    }

    /**
     * Generate an expression and convert the actual value on the stack to the target type.
     */
    private String generateConverted(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        boolean hasTarget = returnTypeInfo != null && returnTypeInfo.type() != ReturnType.VOID;
        if (hasTarget) {
            compiler.getTypeResolver().contextualize(expr, returnTypeInfo.genericTypeInfo());
        }
        if (hasTarget && TypeGuardUtils.enterValue(
                compiler, expr, TypeConversionUtils.getReturnDescriptor(returnTypeInfo))) {
            String type = generateConverted(code, classWriter, expr, returnTypeInfo);
            TypeGuardUtils.exit(compiler);
            return type;
        }
        if (hasTarget && returnTypeInfo.genericTypeInfo() != null
                && returnTypeInfo.genericTypeInfo().getKind() == GenericTypeInfo.Kind.CLASS) {
            ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
            boolean isLiteral = innerExpr instanceof Swc4jAstArrayLit || innerExpr instanceof Swc4jAstObjectLit;
            GenericTypeInfo collectionTypeInfo = !isLiteral
                    ? null : compiler.getMemberResolver().getCollectionTypeInfo(returnTypeInfo.toElementType());
            if (collectionTypeInfo != null && collectionTypeInfo.getKind() != GenericTypeInfo.Kind.CLASS) {
                // The type arguments of a Java collection are the types of the elements of the literal
                return generateConverted(code, classWriter, expr, ReturnTypeInfo.of(getSourceCode(), expr,
                        TypeConversionUtils.getReturnDescriptor(returnTypeInfo), collectionTypeInfo));
            }
        }
        if (hasTarget && returnTypeInfo.genericTypeInfo() != null) {
            LiteralTypeUtils.checkConstant(compiler, expr, returnTypeInfo.toElementType());
        }
        if (hasTarget && returnTypeInfo.genericTypeInfo() != null && LiteralUtils.isContextual(expr)
                && returnTypeInfo.genericTypeInfo().getKind() == GenericTypeInfo.Kind.UNION) {
            // The literal gets the type of the union that fits
            String targetType = TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
            GenericTypeInfo.ElementType unionType = LiteralTypeUtils.findUnionType(
                    compiler, expr, new GenericTypeInfo.ElementType(targetType, returnTypeInfo.genericTypeInfo()));
            if (unionType != null) {
                String type = generateValue(code, classWriter, expr, unionType.type(), unionType.genericTypeInfo());
                ValueConversionUtils.convert(compiler, code, classWriter, expr, type, targetType);
                return targetType;
            }
        }
        if (hasTarget && AstUtils.stripParentheses(expr) instanceof Swc4jAstObjectLit && returnTypeInfo.genericTypeInfo() != null
                && returnTypeInfo.genericTypeInfo().getKind() == GenericTypeInfo.Kind.OBJECT
                && compiler.getObjectLiteralProcessor().isInstanceType(TypeConversionUtils.getReturnDescriptor(returnTypeInfo))) {
            // A callback inferred a concrete object shape, but its erased result is the bound.
            // Keep the full literal behind the interface view so inference and execution agree.
            String target = TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
            String actual = generateValue(code, classWriter, expr, ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP,
                    returnTypeInfo.genericTypeInfo());
            ValueConversionUtils.convert(compiler, code, classWriter, expr, actual, target);
            return target;
        }
        if (hasTarget && generateInstance(code, classWriter, expr, returnTypeInfo)) {
            return TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        }
        String staticType = isFunction(expr, hasTarget)
                ? TypeConversionUtils.getReturnDescriptor(returnTypeInfo)
                : compiler.getTypeResolver().inferTypeFromExpr(expr);
        if (staticType == null) {
            staticType = CodeBuilder.TYPE_NULL;
        }
        int depth = code.getStackDepth();
        generateByType(code, classWriter, expr, hasTarget ? returnTypeInfo : null);
        if (!code.isReachable()) {
            // The expression never ends normally
            return hasTarget ? TypeConversionUtils.getReturnDescriptor(returnTypeInfo) : staticType;
        }
        if (code.getStackDepth() <= depth) {
            if (hasTarget) {
                throw getNoValueException(expr);
            }
            return ConstantJavaType.ABBR_VOID;
        }
        String type = code.getTopType();
        String targetType = hasTarget ? TypeConversionUtils.getReturnDescriptor(returnTypeInfo) : staticType;
        if (isIntOnStack(type)) {
            // The JVM has one type for all small integers and booleans, so the static type decides.
            // A literal has the target type already, for example a character.
            type = isIntOnStack(staticType) ? staticType : isIntOnStack(targetType) ? targetType : type;
        }
        if (ConstantJavaType.ABBR_VOID.equals(targetType) || CodeBuilder.TYPE_NULL.equals(targetType)) {
            return type;
        }
        if (hasTarget && returnTypeInfo.genericTypeInfo() != null
                && returnTypeInfo.genericTypeInfo().getVariable() == null && !LiteralUtils.isContextual(expr)
                && !CodeBuilder.TYPE_NULL.equals(type)) {
            var required = returnTypeInfo.toElementType();
            if (required.isKind(GenericTypeInfo.Kind.OBJECT)) {
                var value = compiler.getTypeResolver().inferElementType(expr);
                if (!LiteralTypeUtils.isFittingType(compiler, value, required)) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), expr,
                            "The members of " + TypeConversionUtils.descriptorToTypeName(type)
                                    + " do not fit the required object type");
                }
            } else if (required.isKind(GenericTypeInfo.Kind.CLASS) || required.isKind(GenericTypeInfo.Kind.RECORD)
                    || required.isKind(GenericTypeInfo.Kind.ARRAY)) {
                var value = compiler.getTypeResolver().inferElementType(expr);
                boolean mismatch = (required.isKind(GenericTypeInfo.Kind.CLASS) && !required.genericTypeInfo().getElementTypes().isEmpty()
                        && TypeConversionUtils.isObjectDescriptor(type)
                        || value.isKind(GenericTypeInfo.Kind.ARRAY) && required.isKind(GenericTypeInfo.Kind.ARRAY)
                        || required.isKind(GenericTypeInfo.Kind.RECORD) && (value.isKind(GenericTypeInfo.Kind.RECORD)
                        || ValueConversionUtils.isRecordSource(compiler, value.type())))
                        && !LiteralTypeUtils.isFittingType(compiler, value, required);
                if (required.isKind(GenericTypeInfo.Kind.ARRAY) && value.genericTypeInfo() == null
                        && expr instanceof Swc4jAstIdent id && compiler.getMemory().getCompilationContext()
                        .getVariableDetails(id.getSym()).constantExpr() instanceof Swc4jAstArrayLit literal) {
                    mismatch = !LiteralTypeUtils.isFitting(compiler, literal, required);
                }
                if (mismatch) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), expr,
                            "The type arguments do not fit the required type " + TypeConversionUtils.descriptorToTypeName(targetType));
                }
            } else if (required.isKind(GenericTypeInfo.Kind.INTERSECTION)) {
                var value = compiler.getTypeResolver().inferElementType(expr);
                String source = value.type() == null ? type : value.type();
                for (var part : required.genericTypeInfo().getElementTypes()) {
                    if (part.isKind(GenericTypeInfo.Kind.RECORD)) {
                        continue;
                    }
                    if (value.isKind(GenericTypeInfo.Kind.OBJECT)
                            && compiler.getObjectLiteralProcessor().isInstanceType(part.type())) {
                        String missing = compiler.getInterfaceAdapterResolver().findMissingMember(value.genericTypeInfo(), part.type());
                        if (missing != null) {
                            throw new Swc4jByteCodeCompilerException(getSourceCode(), expr, "Missing or incompatible member " + missing);
                        }
                    }
                    if (TypeConversionUtils.isObjectDescriptor(part.type())
                            && !ClassHierarchyUtils.isInterface(compiler, TypeConversionUtils.descriptorToInternalName(part.type()))
                            && !ClassHierarchyUtils.isAssignable(compiler, source, part.type())
                            && !isIntersection(expr, part.type()) && !ArithmeticUtils.isUnknown(compiler, value)) {
                        throw new Swc4jByteCodeCompilerException(getSourceCode(), expr, "The value must extend "
                                + TypeConversionUtils.descriptorToTypeName(part.type()));
                    }
                    if (compiler.getObjectLiteralProcessor().isInstanceType(part.type())
                            && !ClassHierarchyUtils.isAssignable(compiler, source, part.type())) {
                        ValueConversionUtils.checkMembers(compiler, expr, source, part.type());
                    }
                }
            }
        }
        if (hasTarget && compiler.getObjectLiteralProcessor().isInstanceType(targetType)) {
            if (isIntersection(expr, targetType)) {
                // The object has the members of all types of an intersection, but the class file only knows the first one
                compiler.getInterfaceAdapterResolver().generateAdaptation(code, classWriter, expr, targetType);
                return targetType;
            }
            if (!type.equals(targetType) && ClassHierarchyUtils.isAssignable(compiler, targetType, type)
                    && compiler.getInterfaceAdapterResolver().isAdaptable(type, targetType)) {
                ValueConversionUtils.checkMembers(compiler, expr, type, targetType);
            }
            checkMembers(expr, type, targetType);
        }
        if (hasTarget && returnTypeInfo.genericTypeInfo() != null
                && returnTypeInfo.genericTypeInfo().getKind() == GenericTypeInfo.Kind.UNION
                && (ConstantJavaType.LJAVA_LANG_OBJECT.equals(type)
                || TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type)))) {
            // A number stored in a heterogeneous union retains its declared arithmetic after erasure.
            var alternatives = returnTypeInfo.genericTypeInfo().getElementTypes();
            if (alternatives.stream().anyMatch(t -> ConstantJavaType.ABBR_DOUBLE.equals(t.type()))
                    && alternatives.stream().noneMatch(t -> !ConstantJavaType.ABBR_DOUBLE.equals(t.type())
                    && TypeConversionUtils.isNumericPrimitive(t.type()))) {
                if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(type)) {
                    code.invokestatic(classWriter.getConstantPool().addMethodRef(
                            "com/caoccao/swc4j/compiler/jdk17/ast/utils/NumberApiUtils", "widenNumber",
                            "(Ljava/lang/Object;)Ljava/lang/Object;"));
                } else {
                    ValueConversionUtils.convert(compiler, code, classWriter, expr, type, ConstantJavaType.LJAVA_LANG_DOUBLE);
                    type = ConstantJavaType.LJAVA_LANG_DOUBLE;
                }
            }
        }
        ValueConversionUtils.convert(compiler, code, classWriter, expr, type, targetType);
        return targetType;
    }

    /**
     * Generates an expression for its side effects only.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param expr        the expression
     * @throws Swc4jByteCodeCompilerException if the expression cannot be generated
     */
    public void generateDiscarded(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        LineNumberUtils.setLineNumber(compiler, code, innerExpr);
        if (innerExpr instanceof Swc4jAstAssignExpr assignExpr) {
            compiler.getAssignExpressionProcessor().generate(code, classWriter, assignExpr, null, false);
        } else if (innerExpr instanceof Swc4jAstUpdateExpr updateExpr) {
            compiler.getUpdateExpressionProcessor().generate(code, classWriter, updateExpr, null, false);
        } else if (innerExpr instanceof Swc4jAstSeqExpr seqExpr) {
            for (ISwc4jAstExpr childExpr : seqExpr.getExprs()) {
                generateDiscarded(code, classWriter, childExpr);
            }
        } else if (innerExpr instanceof Swc4jAstCondExpr condExpr) {
            compiler.getConditionalExpressionProcessor().generateDiscarded(code, classWriter, condExpr);
        } else if (innerExpr instanceof Swc4jAstBinExpr binExpr && isShortCircuit(binExpr.getOp())) {
            compiler.getBinaryExpressionProcessor().generateDiscarded(code, classWriter, binExpr);
        } else {
            int depth = code.getStackDepth();
            generateByType(code, classWriter, innerExpr, null);
            code.discardTo(depth);
            if (code.isReachable() && depth == 0 && innerExpr instanceof Swc4jAstCallExpr
                    && compiler.getTypeResolver().inferElementType(innerExpr).isKind(GenericTypeInfo.Kind.NEVER)) {
                // The JVM does not know that the function never returns
                code.aconst_null();
                code.athrow();
            }
        }
    }

    /**
     * Generate an element of a list or an entry of a map. The numbers of a list with a declared type are converted.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param expr        the expression
     * @param elementType the declared type or null
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void generateElement(
            CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr expr, GenericTypeInfo.ElementType elementType)
            throws Swc4jByteCodeCompilerException {
        if (elementType == null) {
            generateValue(code, classWriter, expr, ConstantJavaType.LJAVA_LANG_OBJECT);
            return;
        }
        compiler.getTypeResolver().contextualize(expr, elementType.genericTypeInfo());
        String targetType = elementType.getBoxedType();
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        boolean isFunction = innerExpr instanceof Swc4jAstArrowExpr || innerExpr instanceof Swc4jAstFnExpr;
        if (!isFunction && !(innerExpr instanceof Swc4jAstNull) && ArithmeticUtils.isErased(
                compiler, compiler.getTypeResolver().inferTypeFromExpr(expr))) {
            generateValue(code, classWriter, expr, ConstantJavaType.LJAVA_LANG_OBJECT);
            ValueConversionUtils.convertElement(compiler, code, classWriter, expr, targetType);
        } else {
            generateValue(code, classWriter, expr, targetType, elementType.genericTypeInfo());
        }
    }

    /**
     * Generate a literal for an interface of the program, which is an instance and no map.
     */
    private boolean generateInstance(
            CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr expr, ReturnTypeInfo returnTypeInfo)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        String targetType = TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        boolean isArray = innerExpr instanceof Swc4jAstArrayLit;
        if (!isArray && !(innerExpr instanceof Swc4jAstObjectLit) || !TypeConversionUtils.isObjectDescriptor(targetType)
                || isArray && compiler.getInterfaceAdapterResolver().isAdaptable(
                ConstantJavaType.LJAVA_UTIL_ARRAYLIST, targetType)
                || ClassHierarchyUtils.isAssignable(compiler,
                isArray ? ConstantJavaType.LJAVA_UTIL_ARRAYLIST : ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP, targetType)) {
            return false;
        }
        if (innerExpr instanceof Swc4jAstObjectLit objectLit
                && compiler.getObjectLiteralProcessor().isInstanceType(targetType)) {
            compiler.getObjectLiteralProcessor().generateInstance(code, classWriter, objectLit,
                    new GenericTypeInfo.ElementType(targetType, returnTypeInfo.genericTypeInfo()));
            return true;
        }
        throw new Swc4jByteCodeCompilerException(getSourceCode(), expr, "An " + (isArray ? "array" : "object")
                + " literal cannot be converted to " + TypeConversionUtils.descriptorToTypeName(targetType));
    }

    /**
     * Generate one of several alternatives. An expression without a value has the value null.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param expr        the expression
     * @param targetType  the wanted type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void generateOptionalValue(
            CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr expr, GenericTypeInfo.ElementType targetType)
            throws Swc4jByteCodeCompilerException {
        String type = targetType.type();
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        boolean isFunction = innerExpr instanceof Swc4jAstArrowExpr || innerExpr instanceof Swc4jAstFnExpr;
        if (!isFunction && (type == null || !TypeConversionUtils.isPrimitiveType(type))
                && ConstantJavaType.ABBR_VOID.equals(compiler.getTypeResolver().inferTypeFromExpr(expr))) {
            generateDiscarded(code, classWriter, expr);
            if (code.isReachable()) {
                code.aconst_null();
            }
        } else {
            generateValue(code, classWriter, expr, type, targetType.genericTypeInfo());
        }
    }

    /**
     * Generates an expression that has to have a value and converts it to the target type.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param expr        the expression
     * @param targetType  the target type descriptor, or null for the type of the expression
     * @return the type descriptor of the value, {@link CodeBuilder#TYPE_NULL} for null without a target type
     * @throws Swc4jByteCodeCompilerException if the expression has no value or cannot be converted
     */
    public String generateValue(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            String targetType) throws Swc4jByteCodeCompilerException {
        return generateValue(code, classWriter, expr, targetType, null);
    }

    /**
     * Generates an expression that has to have a value and converts it to the target type.
     *
     * @param code            the code
     * @param classWriter     the class writer
     * @param expr            the expression
     * @param targetType      the target type descriptor, or null for the type of the expression
     * @param genericTypeInfo the declared content of a collection, which the values of a literal are converted to
     * @return the type descriptor of the value, {@link CodeBuilder#TYPE_NULL} for null without a target type
     * @throws Swc4jByteCodeCompilerException if the expression has no value or cannot be converted
     */
    public String generateValue(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            String targetType,
            GenericTypeInfo genericTypeInfo) throws Swc4jByteCodeCompilerException {
        ReturnTypeInfo returnTypeInfo = targetType == null || CodeBuilder.TYPE_NULL.equals(targetType)
                || ConstantJavaType.ABBR_VOID.equals(targetType)
                ? null : ReturnTypeInfo.of(getSourceCode(), expr, targetType, genericTypeInfo);
        String type = generateConverted(code, classWriter, expr, returnTypeInfo);
        if (ConstantJavaType.ABBR_VOID.equals(type)) {
            throw getNoValueException(expr);
        }
        return type;
    }

    private Swc4jByteCodeCompilerException getNoValueException(ISwc4jAstExpr expr) {
        return new Swc4jByteCodeCompilerException(getSourceCode(), expr,
                "A value is required, but the expression has none");
    }

    /**
     * Is the expression a function that adopts the target type, so its own type does not matter.
     */
    private boolean isFunction(ISwc4jAstExpr expr, boolean hasTarget) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        return hasTarget && (innerExpr instanceof Swc4jAstArrowExpr || innerExpr instanceof Swc4jAstFnExpr
                || compiler.getFunctionTypeResolver().findReference(expr) != null);
    }

    /**
     * Is an expression an object of several types of which one is the wanted type.
     */
    private boolean isIntersection(ISwc4jAstExpr expr, String targetType) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType elementType = LiteralUtils.isContextual(expr)
                ? null : compiler.getTypeResolver().inferElementType(expr);
        return elementType != null && elementType.isKind(GenericTypeInfo.Kind.INTERSECTION)
                && elementType.genericTypeInfo().getElementTypes().stream().anyMatch(
                type -> ClassHierarchyUtils.isAssignable(compiler, type.type(), targetType));
    }
}
