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

import com.caoccao.swc4j.ast.enums.Swc4jAstAssignOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstAssignExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstArrayPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.pat.Swc4jAstObjectPat;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.PatternExtractionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.StringApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Processor for assignment expressions in bytecode compilation.
 */
public final class AssignExpressionProcessor extends BaseAstProcessor<Swc4jAstAssignExpr> {
    /**
     * Constructs a new AssignExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public AssignExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static Swc4jAstBinaryOp getBinaryOp(Swc4jAstAssignOp op) {
        return switch (op) {
            case SubAssign -> Swc4jAstBinaryOp.Sub;
            case MulAssign -> Swc4jAstBinaryOp.Mul;
            case DivAssign -> Swc4jAstBinaryOp.Div;
            case ModAssign -> Swc4jAstBinaryOp.Mod;
            case ExpAssign -> Swc4jAstBinaryOp.Exp;
            case BitAndAssign -> Swc4jAstBinaryOp.BitAnd;
            case BitOrAssign -> Swc4jAstBinaryOp.BitOr;
            case BitXorAssign -> Swc4jAstBinaryOp.BitXor;
            case LShiftAssign -> Swc4jAstBinaryOp.LShift;
            case RShiftAssign -> Swc4jAstBinaryOp.RShift;
            case ZeroFillRShiftAssign -> Swc4jAstBinaryOp.ZeroFillRShift;
            default -> Swc4jAstBinaryOp.Add;
        };
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstAssignExpr assignExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        generate(code, classWriter, assignExpr, returnTypeInfo, true);
    }

    /**
     * Generate an assignment.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param assignExpr     the assignment
     * @param returnTypeInfo the type that the value needs to have, or null
     * @param hasValue       true if the assigned value stays on the stack
     * @throws Swc4jByteCodeCompilerException if the target cannot be assigned
     */
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstAssignExpr assignExpr,
            ReturnTypeInfo returnTypeInfo,
            boolean hasValue) throws Swc4jByteCodeCompilerException {
        var left = assignExpr.getLeft();
        if (left instanceof Swc4jAstArrayPat || left instanceof Swc4jAstObjectPat) {
            generatePattern(code, classWriter, assignExpr, (ISwc4jAstPat) left, hasValue);
            return;
        }
        ValueLocation location = ValueLocation.ofTarget(compiler, left);
        if (location == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), assignExpr, left instanceof Swc4jAstBindingIdent bindingIdent
                    ? "Undefined variable: " + bindingIdent.getId().getSym()
                    : "Cannot resolve the target of the assignment: " + AstUtils.getSourceText(compiler, left));
        }
        location.checkAssignable();
        widenVariable(assignExpr, location);
        location.generateReceiver(code, classWriter);
        location.generateKey(code, classWriter);
        switch (assignExpr.getOp()) {
            case Assign -> {
                generateRight(code, classWriter, assignExpr, location);
                generateStore(code, classWriter, location, hasValue);
            }
            case AndAssign, OrAssign, NullishAssign ->
                    generateLogicalAssignment(code, classWriter, assignExpr, location, hasValue);
            default -> {
                location.checkUpdate();
                location.generateDuplicatePrefix(code);
                location.generateLoad(code, classWriter);
                String type = location.getType();
                Swc4jAstBinaryOp op = getBinaryOp(assignExpr.getOp());
                String resultType = ArithmeticUtils.generateOperation(
                        compiler, code, classWriter, assignExpr, op, type, assignExpr.getRight());
                if (isBooleanOperation(assignExpr, op, type)) {
                    resultType = ConstantJavaType.ABBR_BOOLEAN;
                }
                location.convertAssignedValue(code, classWriter, assignExpr, resultType);
                generateStore(code, classWriter, location, hasValue);
            }
        }
    }

    /**
     * Generate an assignment that evaluates its right operand only if the old value asks for it.
     */
    private void generateLogicalAssignment(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstAssignExpr assignExpr,
            ValueLocation location,
            boolean hasValue) throws Swc4jByteCodeCompilerException {
        String type = location.getType();
        int valueSlot = compiler.getMemory().getCompilationContext().getLocalVariableTable().allocateTemporary(type);
        location.generateDuplicatePrefix(code);
        location.generateLoad(code, classWriter);
        CodeGeneratorUtils.storeVariable(code, valueSlot, type);
        int depth = code.getStackDepth();
        List<Integer> keepBranches = List.of();
        boolean isNullish = assignExpr.getOp() == Swc4jAstAssignOp.NullishAssign;
        // A primitive is never null
        boolean isAssigned = !isNullish || !TypeConversionUtils.isPrimitiveType(type);
        if (isAssigned) {
            CodeGeneratorUtils.loadParameter(code, valueSlot, type);
            if (!isNullish) {
                ConditionUtils.convertToCondition(compiler, code, classWriter, assignExpr, type);
            }
            keepBranches = List.of(code.getCurrentOffset());
            switch (assignExpr.getOp()) {
                case AndAssign -> code.ifeq(0);
                case OrAssign -> code.ifne(0);
                default -> code.ifnonnull(0);
            }
            generateRight(code, classWriter, assignExpr, location);
            CodeGeneratorUtils.storeVariable(code, valueSlot, type);
            CodeGeneratorUtils.loadParameter(code, valueSlot, type);
            location.generateStore(code, classWriter);
        }
        if (location.getPrefixSize() > 0) {
            // The old value stays, so nothing needs the receiver and the key
            List<Integer> endBranches = isAssigned ? CodeGeneratorUtils.generateGoto(code) : List.of();
            CodeGeneratorUtils.patchBranches(code, keepBranches);
            code.discardTo(depth - location.getPrefixSize());
            CodeGeneratorUtils.patchBranches(code, endBranches);
        } else {
            CodeGeneratorUtils.patchBranches(code, keepBranches);
        }
        if (hasValue) {
            CodeGeneratorUtils.loadParameter(code, valueSlot, type);
        }
    }

    private void generatePattern(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstAssignExpr assignExpr,
            ISwc4jAstPat pat,
            boolean hasValue) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr right = assignExpr.getRight();
        PatternExtractionUtils.checkConstants(compiler, pat, right);
        String type = compiler.getExpressionProcessor().generateValue(code, classWriter, right, null);
        if (hasValue) {
            if (CodeGeneratorUtils.getSlotSize(type) == 2) {
                code.dup2();
            } else {
                code.dup();
            }
        }
        PatternExtractionUtils.generateExtraction(compiler, code, classWriter, pat, new GenericTypeInfo.ElementType(
                type, compiler.getTypeResolver().inferGenericTypeInfo(right)), null);
    }

    private void generateRight(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstAssignExpr assignExpr,
            ValueLocation location) throws Swc4jByteCodeCompilerException {
        String type = location.getType();
        compiler.getTypeResolver().contextualize(assignExpr.getRight(), location.getGenericTypeInfo());
        String rightType = compiler.getTypeResolver().inferTypeFromExpr(assignExpr.getRight());
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(type) && rightType != null
                && TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(rightType))) {
            // A number that is assigned to a string becomes a string
            compiler.getExpressionProcessor().generateValue(code, classWriter, assignExpr.getRight(), null);
            StringApiUtils.convertToString(code, classWriter, rightType);
            return;
        }
        if (location.isCheckingValue()) {
            location.convertAssignedValue(code, classWriter, assignExpr.getRight(),
                    compiler.getExpressionProcessor().generateValue(code, classWriter, assignExpr.getRight(), null));
            return;
        }
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, assignExpr.getRight(), type, location.getGenericTypeInfo());
    }

    private void generateStore(
            CodeBuilder code,
            ClassWriter classWriter,
            ValueLocation location,
            boolean hasValue) throws Swc4jByteCodeCompilerException {
        if (hasValue) {
            location.generateDuplicate(code, location.getType());
        }
        location.generateStore(code, classWriter);
    }

    /**
     * Infer the type of an assignment.
     *
     * @param assignExpr the assignment
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstAssignExpr assignExpr)
            throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        if (assignExpr.getLeft() instanceof Swc4jAstArrayPat || assignExpr.getLeft() instanceof Swc4jAstObjectPat) {
            return typeResolver.inferElementType(assignExpr.getRight());
        }
        ValueLocation location = ValueLocation.ofTarget(compiler, assignExpr.getLeft());
        if (location == null) {
            return GenericTypeInfo.ElementType.OBJECT;
        }
        // An erased location keeps the assigned object, whose type the expression knows
        return location.isErased() && assignExpr.getOp() == Swc4jAstAssignOp.Assign
                ? typeResolver.inferElementType(assignExpr.getRight())
                : new GenericTypeInfo.ElementType(location.getType(), location.getGenericTypeInfo());
    }

    private boolean isBooleanOperation(Swc4jAstAssignExpr assignExpr, Swc4jAstBinaryOp op, String type)
            throws Swc4jByteCodeCompilerException {
        String rightType = compiler.getTypeResolver().inferTypeFromExpr(assignExpr.getRight());
        return (op == Swc4jAstBinaryOp.BitAnd || op == Swc4jAstBinaryOp.BitOr || op == Swc4jAstBinaryOp.BitXor)
                && rightType != null
                && ConstantJavaType.ABBR_BOOLEAN.equals(TypeConversionUtils.getPrimitiveType(type))
                && ConstantJavaType.ABBR_BOOLEAN.equals(TypeConversionUtils.getPrimitiveType(rightType));
    }

    /**
     * A variable whose type was inferred adapts to the type of the value.
     */
    private void widenVariable(Swc4jAstAssignExpr assignExpr, ValueLocation location)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAst declaration = location.getInferredDeclaration();
        if (declaration == null) {
            return;
        }
        String type = location.getType();
        String valueType = compiler.getTypeResolver().inferTypeFromExpr(assignExpr.getRight());
        switch (assignExpr.getOp()) {
            case Assign, AndAssign, OrAssign, NullishAssign -> {
            }
            default -> valueType = valueType == null ? null : ArithmeticUtils.getResultType(
                    compiler, getBinaryOp(assignExpr.getOp()), type, valueType);
        }
        if (ConstantJavaType.ABBR_INTEGER.equals(ValueConversionUtils.getEnumValueType(compiler, type))
                && valueType != null
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(valueType))) {
            compiler.getMemory().getInferredTypes().widenEnum(declaration, ConstantJavaType.ABBR_INTEGER);
            return;
        }
        if (assignExpr.getOp() == Swc4jAstAssignOp.Assign || assignExpr.getOp() == Swc4jAstAssignOp.AddAssign
                || assignExpr.getOp() == Swc4jAstAssignOp.SubAssign || assignExpr.getOp() == Swc4jAstAssignOp.MulAssign) {
            compiler.getTypeResolver().addInferredSources(assignExpr.getRight(), declaration, type);
        }
        compiler.getMemory().getInferredTypes().widen(declaration, type, valueType);
    }
}
